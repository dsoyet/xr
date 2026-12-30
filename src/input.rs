use openxr as xr;

pub struct Trigger {
    set: xr::ActionSet,
    action: xr::Action<f32>,
}

impl Trigger {
    pub fn new(instance: &xr::Instance, session: &xr::Session<xr::Vulkan>) -> xr::Result<Self> {
        let set = instance.create_action_set("input", "Input", 0)?;
        let action = set.create_action("trigger", "Right trigger", &[])?;
        instance.suggest_interaction_profile_bindings(
            instance.string_to_path("/interaction_profiles/oculus/touch_controller")?,
            &[xr::Binding::new(
                &action,
                instance.string_to_path("/user/hand/right/input/trigger/value")?,
            )],
        )?;
        session.attach_action_sets(&[&set])?;
        Ok(Self { set, action })
    }

    pub fn value(&self, session: &xr::Session<xr::Vulkan>) -> xr::Result<Option<f32>> {
        session.sync_actions(&[(&self.set).into()])?;
        let state = self.action.state(session, xr::Path::NULL)?;
        Ok(state.is_active.then_some(state.current_state))
    }
}
