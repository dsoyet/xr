use openxr as xr;

pub struct Trigger {
    set: xr::ActionSet,
    action: xr::Action<f32>,
    down: bool,
}

impl Trigger {
    pub fn new(instance: &xr::Instance, session: &xr::Session<xr::Vulkan>) -> xr::Result<Self> {
        let set = instance.create_action_set("test", "Test", 0)?;
        let action = set.create_action("trigger", "Right trigger", &[])?;
        instance.suggest_interaction_profile_bindings(
            instance.string_to_path("/interaction_profiles/oculus/touch_controller")?,
            &[xr::Binding::new(
                &action,
                instance.string_to_path("/user/hand/right/input/trigger/value")?,
            )],
        )?;
        session.attach_action_sets(&[&set])?;
        Ok(Self {
            set,
            action,
            down: false,
        })
    }

    pub fn pressed(&mut self, session: &xr::Session<xr::Vulkan>) -> xr::Result<bool> {
        session.sync_actions(&[(&self.set).into()])?;
        let state = self.action.state(session, xr::Path::NULL)?;
        let down = state.is_active && state.current_state > 0.5;
        let pressed = down && !self.down;
        self.down = down;
        Ok(pressed)
    }
}
