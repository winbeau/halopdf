//! The layout services the trials check: bodies, measured blocks, the label column, `measure_slot` and
//! `arrange`, with placeholder children that take a given size.

use crate::contract::{Common, Component, Cx, MeasureCx, Role};
use crate::layout::{BodyLayout, place_in_flow, run_body};
use crate::runtime::memory::sub;
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::{Metrics, Sense};
use egui::{Rect, Response, Ui, Vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Runs a body laid out by `layout` under `key` and places one child per entry of `sizes` in flow, as step 6
/// does. Returns each child's rect.
pub(in crate) fn body(ui: &mut Ui, key: &'static str, layout: &BodyLayout, sizes: &[Vec2]) -> Vec<Rect> {
    let id = sub(ui.scope_id(), key);
    let place = |ui: &mut Ui| sizes.iter().map(|size| place_in_flow(ui, *size)).collect::<Vec<_>>();
    let builder = egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()).sizing_pass().invisible();
    let env = crate::runtime::env::Env::of(ui);
    crate::runtime::measure::run(&ui.ctx().clone(), || ui.scope_builder(builder, |ui| run_body(ui, &env, id, layout, Vec2::ZERO, place)));
    run_body(ui, &env, id, layout, Vec2::ZERO, place)
}

/// A placeholder child of a fixed size: a leaf that measures `size`, senses nothing and paints nothing.
#[derive(Component)]
pub(in crate) struct Block {
    #[common]
    common: Common,
    size: Vec2,
    measures: Option<Arc<AtomicUsize>>,
}

impl Block {
    /// A child that takes `size`.
    pub(in crate) const fn new(size: Vec2) -> Self {
        Block { common: Common::new(), size, measures: None }
    }

    /// Counts each call of its measure in `measures`.
    pub(in crate) fn counted(mut self, measures: &Arc<AtomicUsize>) -> Self {
        self.measures = Some(measures.clone());
        self
    }
}

/// The style of a `Block`: no padding.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
pub(in crate) struct BlockStyle {
    #[style(metrics)]
    metrics: Metrics,
}

impl Component for Block {
    const ROLE: Role = Role::None;
    const PARTS: bool = false;
    const STOPS: bool = false;
    type Style = BlockStyle;
    type Output = Response;

    fn style(_: &StyleCx<'_>, _: BlockStyleKey) -> BlockStyle {
        BlockStyle { metrics: Metrics::new() }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        if let Some(measures) = &self.measures {
            measures.fetch_add(1, Ordering::Relaxed);
        }
        self.size
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

/// Runs `body` in a child `Ui` whose region is `rect`.
pub(in crate) fn in_region<R>(ui: &mut Ui, rect: egui::Rect, body: impl FnOnce(&mut Ui) -> R) -> R {
    crate::runtime::egui::child::block(ui, Some(rect), egui::Layout::top_down(egui::Align::Min), body).0
}

/// Takes `size` in the layout of `ui` and returns its rect.
pub(in crate) fn allocate(ui: &mut Ui, size: Vec2) -> egui::Rect {
    crate::runtime::egui::alloc::space(ui, size)
}

