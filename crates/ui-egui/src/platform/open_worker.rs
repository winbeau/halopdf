//! Native document reads and preparation run on the host's job queue, away from the frame thread.

use std::path::PathBuf;
use std::sync::Arc;

use craft::host::queue::{Cancel, JobQueue, QueueOptions, QueueOrder};
use craft::host::{Host, Wake};
use halopdf_engine::{OpenContext, PreparedDocument, SourceKind};
use halopdf_render::OpenError;

/// Where an open reads its bytes from.
pub(crate) enum Input {
    Path(PathBuf),
    RemotePath(PathBuf),
    /// The recovery store's copy, at the path its entry names.
    Recovery(PathBuf),
    Bytes(Arc<Vec<u8>>),
}

pub(crate) enum ResultKind {
    Conversion(Arc<Vec<u8>>),
    /// An Office document, which is converted on a queue of its own: that takes seconds to minutes, and other files
    /// open meanwhile.
    Office(Arc<Vec<u8>>),
    Prepared {
        bytes: Arc<Vec<u8>>,
        result: Box<Result<PreparedDocument, OpenError>>,
        /// The named destination the open was asked to show and what the document's name tree says of it, looked
        /// up here with the document so the tab opens at it (#3425).
        named: Option<(String, Option<(usize, halopdf_render::DestView)>)>,
    },
    ReadFailed(String),
    /// There is no file at the path.
    Missing(String),
    RemoteFailed(String),
    RecoveryFailed(String),
    Failed(String),
}

/// One open to prepare; its key on the queue is the open's token.
pub(crate) struct Job {
    pub context: OpenContext,
    pub name: String,
    pub path: Option<String>,
    pub password: Option<zeroize::Zeroizing<String>>,
    pub input: Input,
    /// The named destination to look up once the document is prepared.
    pub named: Option<String>,
}

/// The queue that prepares opens: one lane, oldest first, so files open in the order they were
/// asked for.
pub(crate) fn queue(host: &Host, wake: Wake) -> JobQueue<u64, ResultKind> {
    JobQueue::new(host.jobs_shared().clone(), wake, QueueOptions { lanes: 1, name: "halopdf-open", order: QueueOrder::OldestFirst })
}

/// Prepares `job`; a panic inside the engine becomes a failed open, since the queue delivers
/// nothing for a panicked job.
pub(crate) fn run(job: Job, cancel: &Cancel) -> ResultKind {
    halopdf_engine::guard(|| prepare(job, cancel)).unwrap_or_else(|_| ResultKind::Failed("opening failed unexpectedly in the background".into()))
}

/// The bytes of a recovery copy. Only a regular file is read: a FIFO planted in the recovery
/// folder would block the worker forever, and a folder has nothing to read.
pub(crate) fn read_recovery_copy(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    if !std::fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "a recovery copy is a regular file"));
    }
    std::fs::read(path)
}

fn prepare(job: Job, cancel: &Cancel) -> ResultKind {
    let bytes = match &job.input {
        Input::Path(path) => match std::fs::read(path) {
            Ok(bytes) => Arc::new(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return ResultKind::Missing(error.to_string()),
            Err(error) => return ResultKind::ReadFailed(error.to_string()),
        },
        Input::RemotePath(path) => match halopdf_engine::read_remote_document(path) {
            Ok(bytes) => Arc::new(bytes),
            Err(error) => return ResultKind::RemoteFailed(error.to_string()),
        },
        Input::Recovery(path) => match read_recovery_copy(path) {
            Ok(bytes) => Arc::new(bytes),
            Err(error) => return ResultKind::RecoveryFailed(error.to_string()),
        },
        Input::Bytes(bytes) => bytes.clone(),
    };
    if cancel.is_cancelled() {
        return ResultKind::Failed("the open was cancelled".into());
    }
    match halopdf_engine::source_kind(&job.name, &bytes) {
        // The Mac takes a moment to read a photo of a phone. One it can't read is refused where it would become a PDF.
        Some(SourceKind::Image) => {
            return ResultKind::Conversion(halopdf_engine::ready_picture(&job.name, bytes.as_ref().clone()).map_or(bytes, Arc::new));
        }
        Some(SourceKind::Text) => return ResultKind::Conversion(bytes),
        Some(SourceKind::Office) => return ResultKind::Office(bytes),
        Some(SourceKind::Pdf) | None => {}
    }
    let password = job.password.as_deref().map(String::as_str);
    let result = job.context.prepare_open(job.name, job.path, bytes.clone(), password);
    let named = job
        .named
        .filter(|_| result.is_ok() && !cancel.is_cancelled())
        .map(|name| (name.clone(), halopdf_render::named_destination(bytes.clone(), password, &name)));
    ResultKind::Prepared { bytes, result: Box::new(result), named }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;
