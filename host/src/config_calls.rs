// Per-type ConfigImpl dump/load entry points (mangled names from libdusklight_game.so).
// dump returns nlohmann::json by value: AAPCS64 indirect result (x8),
// so the Rust declarations take (impl_this, var) and return JsonBuf.
use crate::settings_table::VarType;
use crate::ffi_mirror::{LibcppStringView, JsonBuf};

unsafe extern "C" {
    #[link_name = "_ZN4dusk6config12GetConfigVarENSt6__ndk117basic_string_viewIcNS1_11char_traitsIcEEEE"]
    pub fn config_get_var(name: LibcppStringView) -> *mut u8;
    #[link_name = "_ZN4dusk6config4saveEv"]
    pub fn config_save();
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIbE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_Bool(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIbE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_Bool(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIaE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_I8(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIaE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_I8(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIhE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_U8(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIhE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_U8(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIsE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_I16(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIsE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_I16(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplItE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_U16(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplItE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_U16(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIiE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_I32(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIiE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_I32(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIjE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_U32(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIjE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_U32(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIlE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_I64(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIlE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_I64(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplImE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_U64(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplImE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_U64(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIfE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_F32(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIfE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_F32(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplIdE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_F64(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplIdE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS8_6vectorENS8_12basic_stringIcNS8_11char_traitsIcEENS8_9allocatorIcEEEEblmdSE_NS6_14adl_serializerENSA_IhNSE_IhEEEEvEE"]
    pub fn load_F64(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINSt6__ndk112basic_stringIcNS2_11char_traitsIcEENS2_9allocatorIcEEEEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_Str(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINSt6__ndk112basic_stringIcNS2_11char_traitsIcEENS2_9allocatorIcEEEEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINS2_3mapENS2_6vectorES8_blmdS6_NSD_14adl_serializerENSG_IhNS6_IhEEEEvEE"]
    pub fn load_Str(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_2ui13ControlLayoutEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_Layout(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_2ui13ControlLayoutEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENSA_6vectorENSA_12basic_stringIcNSA_11char_traitsIcEENSA_9allocatorIcEEEEblmdSG_NS8_14adl_serializerENSC_IhNSG_IhEEEEvEE"]
    pub fn load_Layout(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_9BloomModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumBloomMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_9BloomModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumBloomMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_16DepthOfFieldModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumDepthOfFieldMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_16DepthOfFieldModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumDepthOfFieldMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_9ResamplerEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumResampler(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_9ResamplerEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumResampler(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_12GameLanguageEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumGameLanguage(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_12GameLanguageEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumGameLanguage(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_21DiscVerificationStateEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumDiscVerificationState(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_21DiscVerificationStateEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumDiscVerificationState(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_15FrameInterpModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumFrameInterpMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_15FrameInterpModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumFrameInterpMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_13LetterboxModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumLetterboxMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_13LetterboxModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumLetterboxMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_14TouchTargetingEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumTouchTargeting(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_14TouchTargetingEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumTouchTargeting(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_11MenuScalingEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumMenuScaling(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_11MenuScalingEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumMenuScaling(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_19AlwaysGreatspinModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumAlwaysGreatspinMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_19AlwaysGreatspinModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumAlwaysGreatspinMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_14MagicArmorModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumMagicArmorMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_14MagicArmorModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumMagicArmorMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

unsafe extern "C" {
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_15AudioOutputModeEE10dumpToJsonERKNS0_13ConfigVarBaseE"]
    pub fn dump_EnumAudioOutputMode(impl_this: *const u8, var: *const u8) -> JsonBuf;
    #[link_name = "_ZNK4dusk6config10ConfigImplINS_15AudioOutputModeEE12loadFromJsonERNS0_13ConfigVarBaseERKN8nlohmann16json_abi_v3_12_010basic_jsonINSt6__ndk13mapENS9_6vectorENS9_12basic_stringIcNS9_11char_traitsIcEENS9_9allocatorIcEEEEblmdSF_NS7_14adl_serializerENSB_IhNSF_IhEEEEvEE"]
    pub fn load_EnumAudioOutputMode(impl_this: *const u8, var: *mut u8, json: *const u8);
}

pub fn dump_for_type(tag: VarType, impl_this: *const u8, var: *const u8, sret: *mut u8) {
    let result = unsafe { match tag {
        VarType::Bool => dump_Bool(impl_this, var),
        VarType::I8 => dump_I8(impl_this, var),
        VarType::U8 => dump_U8(impl_this, var),
        VarType::I16 => dump_I16(impl_this, var),
        VarType::U16 => dump_U16(impl_this, var),
        VarType::I32 => dump_I32(impl_this, var),
        VarType::U32 => dump_U32(impl_this, var),
        VarType::I64 => dump_I64(impl_this, var),
        VarType::U64 => dump_U64(impl_this, var),
        VarType::F32 => dump_F32(impl_this, var),
        VarType::F64 => dump_F64(impl_this, var),
        VarType::Str => dump_Str(impl_this, var),
        VarType::Layout => dump_Layout(impl_this, var),
        VarType::EnumBloomMode => dump_EnumBloomMode(impl_this, var),
        VarType::EnumDepthOfFieldMode => dump_EnumDepthOfFieldMode(impl_this, var),
        VarType::EnumResampler => dump_EnumResampler(impl_this, var),
        VarType::EnumGameLanguage => dump_EnumGameLanguage(impl_this, var),
        VarType::EnumDiscVerificationState => dump_EnumDiscVerificationState(impl_this, var),
        VarType::EnumFrameInterpMode => dump_EnumFrameInterpMode(impl_this, var),
        VarType::EnumLetterboxMode => dump_EnumLetterboxMode(impl_this, var),
        VarType::EnumTouchTargeting => dump_EnumTouchTargeting(impl_this, var),
        VarType::EnumMenuScaling => dump_EnumMenuScaling(impl_this, var),
        VarType::EnumAlwaysGreatspinMode => dump_EnumAlwaysGreatspinMode(impl_this, var),
        VarType::EnumMagicArmorMode => dump_EnumMagicArmorMode(impl_this, var),
        VarType::EnumAudioOutputMode => dump_EnumAudioOutputMode(impl_this, var),
    } };
    unsafe { std::ptr::copy_nonoverlapping(result.0.as_ptr(), sret, 32) };
    std::mem::forget(result);
}

pub fn load_for_type(tag: VarType, impl_this: *const u8, var: *mut u8, json: *const u8) {
    unsafe { match tag {
        VarType::Bool => load_Bool(impl_this, var, json),
        VarType::I8 => load_I8(impl_this, var, json),
        VarType::U8 => load_U8(impl_this, var, json),
        VarType::I16 => load_I16(impl_this, var, json),
        VarType::U16 => load_U16(impl_this, var, json),
        VarType::I32 => load_I32(impl_this, var, json),
        VarType::U32 => load_U32(impl_this, var, json),
        VarType::I64 => load_I64(impl_this, var, json),
        VarType::U64 => load_U64(impl_this, var, json),
        VarType::F32 => load_F32(impl_this, var, json),
        VarType::F64 => load_F64(impl_this, var, json),
        VarType::Str => load_Str(impl_this, var, json),
        VarType::Layout => load_Layout(impl_this, var, json),
        VarType::EnumBloomMode => load_EnumBloomMode(impl_this, var, json),
        VarType::EnumDepthOfFieldMode => load_EnumDepthOfFieldMode(impl_this, var, json),
        VarType::EnumResampler => load_EnumResampler(impl_this, var, json),
        VarType::EnumGameLanguage => load_EnumGameLanguage(impl_this, var, json),
        VarType::EnumDiscVerificationState => load_EnumDiscVerificationState(impl_this, var, json),
        VarType::EnumFrameInterpMode => load_EnumFrameInterpMode(impl_this, var, json),
        VarType::EnumLetterboxMode => load_EnumLetterboxMode(impl_this, var, json),
        VarType::EnumTouchTargeting => load_EnumTouchTargeting(impl_this, var, json),
        VarType::EnumMenuScaling => load_EnumMenuScaling(impl_this, var, json),
        VarType::EnumAlwaysGreatspinMode => load_EnumAlwaysGreatspinMode(impl_this, var, json),
        VarType::EnumMagicArmorMode => load_EnumMagicArmorMode(impl_this, var, json),
        VarType::EnumAudioOutputMode => load_EnumAudioOutputMode(impl_this, var, json),
    } }
}
