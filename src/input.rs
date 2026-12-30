use openxr as xr;

/// A synchronized right Touch sample. Aim is in LOCAL at predicted display time.
#[derive(Clone, Copy, Debug)]
pub struct Controller {
    pub aim: xr::Posef,
    pub trigger: f32,
    pub grip: f32,
    pub a: bool,
    pub b: bool,
    pub stick: [f32; 2],
    pub stick_click: bool,
}

pub struct Input {
    set: xr::ActionSet,
    trigger: xr::Action<f32>,
    touch: Option<Touch>,
}
struct Touch {
    space: xr::Space,
    aim: xr::Action<xr::Posef>,
    grip: xr::Action<f32>,
    a: xr::Action<bool>,
    b: xr::Action<bool>,
    stick: xr::Action<xr::Vector2f>,
    stick_click: xr::Action<bool>,
}

impl Input {
    pub fn new(
        instance: &xr::Instance,
        session: &xr::Session<xr::Vulkan>,
        full: bool,
    ) -> xr::Result<Self> {
        let set = instance.create_action_set("input", "Input", 0)?;
        let trigger = set.create_action("trigger", "Right trigger", &[])?;
        let path = |name| instance.string_to_path(&format!("/user/hand/right/input/{name}"));
        let profile = instance.string_to_path("/interaction_profiles/oculus/touch_controller")?;
        let mut bindings = vec![xr::Binding::new(&trigger, path("trigger/value")?)];
        let touch = if full {
            let aim = set.create_action("aim", "Right aim", &[])?;
            let grip = set.create_action("grip", "Right grip", &[])?;
            let a = set.create_action("a", "A", &[])?;
            let b = set.create_action("b", "B", &[])?;
            let stick = set.create_action("stick", "Right stick", &[])?;
            let stick_click = set.create_action("stick_click", "Right stick click", &[])?;
            bindings.extend([
                xr::Binding::new(&aim, path("aim/pose")?),
                xr::Binding::new(&grip, path("squeeze/value")?),
                xr::Binding::new(&a, path("a/click")?),
                xr::Binding::new(&b, path("b/click")?),
                xr::Binding::new(&stick, path("thumbstick")?),
                xr::Binding::new(&stick_click, path("thumbstick/click")?),
            ]);
            instance.suggest_interaction_profile_bindings(profile, &bindings)?;
            let space = aim.create_space(session, xr::Path::NULL, xr::Posef::IDENTITY)?;
            Some(Touch {
                space,
                aim,
                grip,
                a,
                b,
                stick,
                stick_click,
            })
        } else {
            instance.suggest_interaction_profile_bindings(profile, &bindings)?;
            None
        };
        session.attach_action_sets(&[&set])?;
        Ok(Self {
            set,
            trigger,
            touch,
        })
    }

    pub fn sample(
        &self,
        session: &xr::Session<xr::Vulkan>,
        base: &xr::Space,
        time: xr::Time,
    ) -> xr::Result<(Option<f32>, Option<Controller>)> {
        session.sync_actions(&[(&self.set).into()])?;
        let sub = xr::Path::NULL;
        let state = self.trigger.state(session, sub)?;
        let trigger = state.is_active.then_some(state.current_state);
        let Some(t) = &self.touch else {
            return Ok((trigger, None));
        };
        if !t.aim.is_active(session, sub)? {
            return Ok((trigger, None));
        }
        let loc = t.space.locate(base, time)?;
        if !loc.location_flags.contains(
            xr::SpaceLocationFlags::ORIENTATION_VALID | xr::SpaceLocationFlags::POSITION_VALID,
        ) {
            return Ok((trigger, None));
        }
        let stick = t.stick.state(session, sub)?;
        let grip = t.grip.state(session, sub)?;
        let button = |action: &xr::Action<bool>| {
            action
                .state(session, sub)
                .map(|s| s.is_active && s.current_state)
        };
        Ok((
            trigger,
            Some(Controller {
                aim: loc.pose,
                trigger: trigger.unwrap_or_default(),
                grip: if grip.is_active {
                    grip.current_state
                } else {
                    0.
                },
                a: button(&t.a)?,
                b: button(&t.b)?,
                stick_click: button(&t.stick_click)?,
                stick: if stick.is_active {
                    [stick.current_state.x, stick.current_state.y]
                } else {
                    [0.; 2]
                },
            }),
        ))
    }
}
