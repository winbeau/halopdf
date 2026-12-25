//! A picture of a signature for the signature pad: its paper is taken away as it is read, with a switch and a strength under
//! the user's eyes.

use std::sync::{Arc, Mutex, PoisonError};

use halopdf_behavior::EditEvent;
use halopdf_engine::cutout::{DEFAULT_STRENGTH, Kind, MAX_SIDE, Picture, Prepared, Settings};
use halopdf_engine::seal::read_picture;
use halopdf_host::queue::{JobQueue, Priority, QueueOptions};
use halopdf_host::{Host, Wake};
use halopdf_review::ui::signature::ImageImport;
use halopdf_review::{SignatureDraft, SignatureImage};
use halopdf_ui::choice::Checkbox;
use halopdf_ui::contract::{Bind, Props as _, Show as _};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::form::SliderField;

/// A picture on paper: as it came, and with its mark found.
#[derive(Clone)]
struct OnPaper {
    source: SignatureImage,
    ready: Option<Arc<Prepared>>,
}

/// What the job that reads a picture leaves for the controls: `None` for a picture that has no paper.
type Shared = Arc<Mutex<Option<OnPaper>>>;

fn image_of(picture: &Picture) -> SignatureImage {
    SignatureImage::new(picture.width(), picture.height(), picture.rgba().to_vec())
}

fn cut(ready: &Prepared, strength: u8) -> Option<SignatureImage> {
    ready.cut(Settings { strength, one_ink: true }).ok().as_ref().map(image_of)
}

/// Reads a picture and takes its paper away. One that is see-through already stays as it is, and so does one in which no ink is
/// found.
fn read(bytes: &[u8], shared: &Shared) -> Option<SignatureImage> {
    let picture = halopdf_engine::guard(|| read_picture("", bytes).ok()).ok().flatten()?;
    let clear = picture.has_clear_parts();
    let source = image_of(&picture.fitted(MAX_SIDE));
    let ready = (!clear).then(|| halopdf_engine::guard(|| Prepared::new(&picture, Kind::Signature).ok()).ok().flatten()).flatten().map(Arc::new);
    let image = ready.as_ref().and_then(|r| cut(r, DEFAULT_STRENGTH)).unwrap_or_else(|| source.clone());
    *shared.lock().unwrap_or_else(PoisonError::into_inner) = (!clear).then_some(OnPaper { source, ready });
    Some(image)
}

/// The picture `bytes` of the file `name` without its paper.
pub(crate) fn without_paper(name: &str, bytes: &[u8]) -> Result<SignatureImage, String> {
    read_picture(name, bytes)?;
    read(bytes, &Shared::default()).ok_or_else(|| tl!("The picture is empty or too large.").to_owned())
}

/// The Image tab's import for the signature pad.
pub(crate) fn signature(host: Arc<Host>, wake: Wake) -> ImageImport {
    let shared = Shared::default();
    let options = QueueOptions { name: "signature-paper", ..QueueOptions::default() };
    let queue: JobQueue<u8, (u8, Option<SignatureImage>)> = JobQueue::new(host.jobs_shared().clone(), wake, options);
    let (mut without, mut strength) = (true, DEFAULT_STRENGTH);
    // The picture the controls are for, by the key of its pixels.
    let mut shown: Option<u64> = None;
    let of_read = shared.clone();
    ImageImport {
        extensions: halopdf_engine::PICTURE_EXTENSIONS.to_vec(),
        read: Arc::new(move |bytes| read(bytes, &of_read)),
        controls: Box::new(move |ui, draft: &mut SignatureDraft| {
            Text::new(tl!("Choose a photo or a scan of your signature: its paper is taken away. A picture that is see-through stays as it is."))
                .shade(Shade::Muted)
                .show(ui);
            let Some(picture) = shared.lock().unwrap_or_else(PoisonError::into_inner).clone() else { return };
            if shown != Some(picture.source.key()) {
                shown = Some(picture.source.key());
                (without, strength) = (picture.ready.is_some(), DEFAULT_STRENGTH);
            }
            // Cleared, or a signature saved before: the picture is not this one any more.
            let Some(ready) = picture.ready.filter(|_| draft.image.is_some()) else { return };
            while let Some(done) = queue.try_recv() {
                let (at, image) = done.result;
                if at == strength
                    && without
                    && let Some(image) = image
                {
                    draft.image = Some(image);
                }
            }
            let mut again = Checkbox::new(Bind::bound(&mut without)).label(tl!("Remove the paper")).show(ui).events.committed().is_some();
            if again && !without {
                draft.image = Some(picture.source.clone());
            }
            if without {
                let mut value = f64::from(strength);
                let out = SliderField::new(tl!("Paper removal strength"), Bind::bound(&mut value), 0.0..=100.0).step(1.0).show(ui);
                for event in out.edit.events.iter() {
                    if let EditEvent::Update { value, .. } | EditEvent::Commit { after: value, .. } | EditEvent::Set { after: value, .. } = event {
                        strength = value.round().clamp(0.0, 100.0) as u8;
                        again = true;
                    }
                }
                if again {
                    let at = strength;
                    queue.submit(0, Priority::VISIBLE, move |_| (at, halopdf_engine::guard(|| cut(&ready, at)).ok().flatten()));
                }
            }
        }),
    }
}
