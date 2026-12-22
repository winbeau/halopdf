//! A document's form actions and scripts, for the panels that show and edit them. HaloPDF does not
//! run the scripts.

/// Document-local PDF field identity used by snapshots, tools and native hit tests.
pub fn field_object_id(object: halopdf_cos::ObjRef) -> u64 {
    (u64::from(object.num) << 16) | u64::from(object.generation)
}

impl crate::Document {
    /// Field Properties ▸ Actions: field `name`'s action per trigger.
    pub fn field_actions(&self, name: &str) -> Vec<(halopdf_forms::Trigger, halopdf_forms::FieldAction)> {
        self.editor.as_ref().and_then(|e| halopdf_forms::field_actions(&e.cos, name).ok()).unwrap_or_default()
    }

    /// Field Properties ▸ Actions: how many actions are chained after each trigger's first one.
    pub fn field_action_chains(&self, name: &str) -> Vec<(halopdf_forms::Trigger, usize)> {
        self.editor.as_ref().and_then(|e| halopdf_forms::field_action_chains(&e.cos, name).ok()).unwrap_or_default()
    }

    /// Document JavaScripts (name, source), in name order.
    pub fn document_scripts(&self) -> Vec<(String, String)> {
        self.editor.as_ref().map(|e| halopdf_forms::document_scripts_named(&e.cos)).unwrap_or_default()
    }
}
