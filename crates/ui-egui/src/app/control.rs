use super::HaloPdfApp;

/// The agent folders an agent's request leaves in force while the input it queued is handled.
pub(crate) struct AgentInput {
    guard: crate::agent_scope::Guard,
    /// The frame the window host was first seen with no queued input left, once it was.
    idle_since: Option<u64>,
}

impl HaloPdfApp {
    /// The agent folders in force for this pass: those of an agent whose queued input is still to
    /// be handled, otherwise none (the person's own input).
    pub(crate) fn agent_scope(&self) -> Option<crate::agent_scope::Guard> {
        self.agent_input.as_ref().map(|input| input.guard.clone())
    }

    /// `ui.state`'s `agents`: the link's status and the launcher's switch; `null` where agents
    /// can't use the window.
    pub(crate) fn agents_ui_state(&self) -> serde_json::Value {
        #[cfg(not(target_arch = "wasm32"))]
        return self.agents_state();
        #[cfg(target_arch = "wasm32")]
        serde_json::Value::Null
    }

    /// An agent's request queued input: its folders stay in force until that input is handled.
    pub(crate) fn hold_agent_input(&mut self, guard: crate::agent_scope::Guard) {
        self.agent_input = Some(AgentInput { guard, idle_since: None });
    }

    /// After a UI pass: once the window host has handled all the queued input, and one more frame
    /// has passed (a shortcut fires its command in the next frame's input), the agent folders are
    /// no longer in force.
    pub(crate) fn settle_agent_input(&mut self, ctx: &egui::Context) {
        let Some(input) = self.agent_input.as_mut() else { return };
        if !craft::ui::runtime::windows::WindowHost::of(ctx).injected_idle() {
            input.idle_since = None;
            return;
        }
        let frame = ctx.cumulative_frame_nr();
        match input.idle_since {
            None => {
                input.idle_since = Some(frame);
                ctx.request_repaint();
            }
            Some(since) if frame > since => self.agent_input = None,
            Some(_) => {}
        }
    }

    /// Enable the UI control channel (opt-in; see [`control`]): `channel` receives the requests,
    /// and `listening` is the loopback server that feeds it (`None` when something else feeds it).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn attach_control(&mut self, channel: craft::automation::ControlChannel, listening: Option<craft::automation::server::Listening>) {
        self.control = Some(channel);
        self.control_server = listening;
    }

    /// Enable the UI control channel (see [`control`]): `channel` receives the page's requests
    /// (`window.halopdf`); the web has no loopback server.
    #[cfg(target_arch = "wasm32")]
    pub fn attach_control(&mut self, channel: craft::automation::ControlChannel) {
        self.control = Some(channel);
    }
}
