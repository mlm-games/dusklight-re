pub const BUTTON_A: u32 = 1 << 0;
pub const BUTTON_B: u32 = 1 << 1;
pub const BUTTON_X: u32 = 1 << 2;
pub const BUTTON_Y: u32 = 1 << 3;
pub const BUTTON_L: u32 = 1 << 4;
pub const BUTTON_R: u32 = 1 << 5;
pub const BUTTON_Z: u32 = 1 << 6;
pub const BUTTON_START: u32 = 1 << 7;
pub const BUTTON_DUP: u32 = 1 << 8;
pub const BUTTON_DDOWN: u32 = 1 << 9;
pub const BUTTON_DLEFT: u32 = 1 << 10;
pub const BUTTON_DRIGHT: u32 = 1 << 11;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostInput {
    pub buttons: u32,
    pub ext_button: u32,
    pub stick_x: i8,
    pub stick_y: i8,
    pub cstick_x: i8,
    pub cstick_y: i8,
    pub trigger_l: u8,
    pub trigger_r: u8,
    pub mouse_dx: i16,
    pub mouse_dy: i16,
    pub focused: u8,
    pub analog_a: u8,
    pub analog_b: u8,
}

impl HostInput {
    pub fn pressed(self, bit: u32) -> bool {
        self.buttons & bit != 0
    }
}
