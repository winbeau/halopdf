//! The memory services the trials check: a stage fixture that implements `Remember`, eviction, `forget` and
//! the id derivations.

use crate::runtime::egui::memory as store;
use crate::runtime::memory::{self, MemoryStage, StageAccess, register_owner, sealed};
use egui::{Context, Id};
use std::fmt::Debug;
use std::hash::Hash;

/// A memory stage opened the way the pipeline opens one at step 3: the owner is registered, then the stage
/// opens for `base`. `finish` is the write-back of step 17. It implements `Remember` over `base`.
pub(in crate) struct Stage {
    stage: MemoryStage,
    base: Id,
}

impl Stage {
    /// A stage whose entries belong to `base`, which is registered as its own owner.
    pub fn open(ctx: &Context, base: Id) -> Self {
        Self::open_owned(ctx, base, base)
    }

    /// A stage keyed by `base` whose entries belong to `owner`, registered here.
    pub(in crate) fn open_owned(ctx: &Context, base: Id, owner: Id) -> Self {
        register_owner(ctx, owner);
        Stage { stage: MemoryStage::open_owned(ctx, base, owner), base }
    }

    /// Writes every slot back to context data.
    pub fn finish(self) {
        self.stage.write_back();
    }
}

impl sealed::Sealed for Stage {}

impl StageAccess for Stage {
    fn stage(&self) -> &MemoryStage {
        &self.stage
    }

    fn stage_mut(&mut self) -> &mut MemoryStage {
        &mut self.stage
    }

    fn base(&self) -> Id {
        self.base
    }
}

/// Removes the session slots under `id`.
pub(in crate) fn forget(ctx: &Context, id: Id) {
    memory::forget(ctx, id);
}

/// Stores `value` in context data under `id`, as a slot's `Drop` may.
pub(in crate) fn put<T: std::any::Any + Clone + Send + Sync>(ctx: &Context, id: Id, value: T) {
    store::put(ctx, id, value);
}

/// The runtime sub-id of `base` for `tag`.
pub(in crate) fn sub(base: Id, tag: impl Hash + Debug) -> Id {
    memory::sub(base, tag)
}

/// The id of a runtime singleton named `name` under `scope`.
pub(in crate) fn global(name: &'static str, scope: impl Hash + Debug) -> Id {
    memory::global(name, scope)
}

