use crate::parameters::MovementParameters;
use crate::pose::Pose;
use crate::state::MovementState;

pub(super) fn update(parameters: &MovementParameters, state: &mut MovementState) {
    let pose = if state.gliding || state.swimming || state.crawling {
        Pose::Compact
    } else if state.sneaking {
        Pose::Sneaking
    } else {
        Pose::Standing
    };
    state.pose = pose;
    let dimensions = parameters.body.dimensions(pose);
    if dimensions.bounds() != state.dimensions.bounds() {
        state.depenetration.resized();
    }
    state.dimensions = dimensions;
}
