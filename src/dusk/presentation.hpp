#pragma once

namespace dusk::presentation {

/** The frame rate the game locks its simulation to. 0 means uncapped. */
float preferred_frame_rate();

void update_frame_rate_preference();

}  // namespace dusk::presentation
