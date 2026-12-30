use openxr::{self as xr, sys};
use std::ptr;

#[derive(Clone, Copy, Debug)]
pub struct HandState {
    /// Check the per-joint location flags before using any pose.
    pub joints: xr::HandJointLocations,
    /// Runtime aim when available and valid. Ignore application gestures while
    /// the system owns this hand.
    pub aim: Option<xr::Posef>,
    pub system_gesture: bool,
    /// Runtime pinch strengths in index, middle, ring, little finger order.
    pub pinch: Option<[f32; 4]>,
}

pub(crate) struct Trackers {
    trackers: [Option<xr::HandTracker>; 2],
    last: [Option<xr::Result<bool>>; 2],
}

impl Trackers {
    pub fn new(session: &xr::Session<xr::Vulkan>, system: xr::SystemId) -> Self {
        let instance = session.instance();
        let supported = instance.supports_hand_tracking(system).unwrap_or_else(|e| {
            log::warn!("Hand tracking query: {e}");
            false
        });
        let trackers = [xr::Hand::LEFT, xr::Hand::RIGHT].map(|hand| {
            if !supported {
                return None;
            }
            match session.create_hand_tracker(hand) {
                Ok(tracker) => Some(tracker),
                Err(e) => {
                    log::warn!("Failed to create {hand:?} hand tracker: {e}");
                    None
                }
            }
        });
        log::info!(
            "XR_EXT_hand_tracking={} supported={supported} XR_FB_hand_tracking_aim={} created={:?}",
            instance.exts().ext_hand_tracking.is_some(),
            instance.exts().fb_hand_tracking_aim.is_some(),
            trackers.each_ref().map(Option::is_some)
        );
        Self {
            trackers,
            last: [None; 2],
        }
    }

    pub fn sample(&mut self, base: &xr::Space, time: xr::Time) -> [Option<HandState>; 2] {
        std::array::from_fn(|i| {
            let state = locate(self.trackers[i].as_ref()?, base, time);
            let active = state.as_ref().map(Option::is_some).map_err(|e| *e);
            if self.last[i] != Some(active) {
                log::info!("xrLocateHandJointsEXT hand={i} active={active:?}");
                self.last[i] = Some(active);
            }
            state.ok().flatten()
        })
    }
}

fn locate(
    tracker: &xr::HandTracker,
    base: &xr::Space,
    time: xr::Time,
) -> xr::Result<Option<HandState>> {
    use sys::HandTrackingAimFlagsFB as Flags;
    let extensions = base.instance().exts();
    let Some(api) = &extensions.ext_hand_tracking else {
        return Ok(None);
    };
    let info = sys::HandJointsLocateInfoEXT {
        ty: sys::HandJointsLocateInfoEXT::TYPE,
        next: ptr::null(),
        base_space: base.as_raw(),
        time,
    };
    let mut aim = sys::HandTrackingAimStateFB {
        ty: sys::HandTrackingAimStateFB::TYPE,
        next: ptr::null_mut(),
        status: Flags::EMPTY,
        aim_pose: xr::Posef::IDENTITY,
        pinch_strength_index: 0.,
        pinch_strength_middle: 0.,
        pinch_strength_ring: 0.,
        pinch_strength_little: 0.,
    };
    let mut joints = [xr::HandJointLocation::default(); xr::HAND_JOINT_COUNT];
    let mut out = sys::HandJointLocationsEXT {
        ty: sys::HandJointLocationsEXT::TYPE,
        next: if extensions.fb_hand_tracking_aim.is_some() {
            (&raw mut aim).cast()
        } else {
            ptr::null_mut()
        },
        is_active: false.into(),
        joint_count: xr::HAND_JOINT_COUNT as u32,
        joint_locations: joints.as_mut_ptr(),
    };
    // The safe wrapper does not accept the FB output chain. Base and tracker
    // belong to the same session and the backing storage lives through this call.
    let result = unsafe { (api.locate_hand_joints)(tracker.as_raw(), &info, &mut out) };
    if result.into_raw() < 0 {
        return Err(result);
    }
    let valid = aim.status.contains(Flags::VALID);
    Ok(bool::from(out.is_active).then_some(HandState {
        joints,
        aim: valid.then_some(aim.aim_pose),
        system_gesture: aim
            .status
            .intersects(Flags::SYSTEM_GESTURE | Flags::MENU_PRESSED),
        pinch: valid.then_some([
            aim.pinch_strength_index,
            aim.pinch_strength_middle,
            aim.pinch_strength_ring,
            aim.pinch_strength_little,
        ]),
    }))
}
