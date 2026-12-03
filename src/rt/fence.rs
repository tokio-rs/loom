use crate::rt::{Access, VersionVec};

/// Shared by every `fence(SeqCst)` in an execution.
///
/// SeqCst fences are part of a single total order, so the order in which two
/// threads run their SeqCst fences changes what each thread can observe. Each
/// SeqCst fence branches on this object, which makes the fences dependent on
/// each other and lets DPOR explore their different orders.
#[derive(Debug, Default)]
pub(super) struct State {
    last_access: Option<Access>,
}

impl State {
    pub(super) fn last_dependent_access(&self) -> Option<&Access> {
        self.last_access.as_ref()
    }

    pub(super) fn set_last_access(&mut self, path_id: usize, version: &VersionVec) {
        Access::set_or_create(&mut self.last_access, path_id, version);
    }
}
