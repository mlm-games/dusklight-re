use std::ffi::{c_char, c_void};
use std::mem::{MaybeUninit, size_of};

unsafe extern "C" {
    fn dusk_host_operator_delete(ptr: *mut c_void);
    fn dusk_host_string_init(storage: *mut c_void, data: *const u8, size: usize);
    fn dusk_host_string_destroy(storage: *mut c_void);
    fn dusk_host_string_data(storage: *const c_void) -> *const u8;
    fn dusk_host_string_size(storage: *const c_void) -> usize;
    #[link_name = "_ZNSt6__ndk119__shared_weak_count16__release_sharedEv"]
    fn release_shared(this: usize);
}

/// Storage for a C++ `std::string`. Sized for any standard library's
/// layout; the C++ shims own the actual object.
#[repr(C)]
pub struct LibcppString([MaybeUninit<usize>; 4]);

impl LibcppString {
    pub fn new(value: &str) -> Self {
        let mut out = MaybeUninit::<Self>::uninit();
        unsafe {
            dusk_host_string_init(out.as_mut_ptr().cast(), value.as_ptr(), value.len());
            out.assume_init()
        }
    }

    pub fn text(&self) -> String {
        unsafe { Self::read_at(std::ptr::from_ref(self).cast()) }
    }

    pub unsafe fn read_at(ptr: *const u8) -> String {
        let data = unsafe { dusk_host_string_data(ptr.cast()) };
        let len = unsafe { dusk_host_string_size(ptr.cast()) };
        if data.is_null() || len > 1 << 26 {
            return String::new();
        }
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data, len) }).into_owned()
    }
}

impl Drop for LibcppString {
    fn drop(&mut self) {
        unsafe { dusk_host_string_destroy(std::ptr::from_mut(self).cast()) };
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LibcppStringView {
    data: *const c_char,
    len: usize,
}

impl LibcppStringView {
    pub fn new(value: &str) -> Self {
        Self { data: value.as_ptr().cast(), len: value.len() }
    }
}

#[repr(C)]
pub struct NativeVec<T> {
    begin: usize,
    end: usize,
    capacity: usize,
    marker: std::marker::PhantomData<T>,
}

impl<T> Default for NativeVec<T> {
    fn default() -> Self {
        Self { begin: 0, end: 0, capacity: 0, marker: std::marker::PhantomData }
    }
}

impl<T> NativeVec<T> {
    pub fn as_slice(&self) -> &[T] {
        if self.begin == 0 { return &[]; }
        let count = self.end.saturating_sub(self.begin) / size_of::<T>();
        unsafe { std::slice::from_raw_parts(self.begin as *const T, count) }
    }
}

impl<T> Drop for NativeVec<T> {
    fn drop(&mut self) {
        if self.begin != 0 {
            let data = std::ptr::slice_from_raw_parts_mut(self.begin as *mut T, self.as_slice().len());
            unsafe {
                std::ptr::drop_in_place(data);
                dusk_host_operator_delete(self.begin as *mut c_void);
            }
        }
    }
}

#[repr(C)]
pub struct SharedPtrRet {
    pub object: usize,
    owner: usize,
    indirect_return: MaybeUninit<usize>,
}

impl Drop for SharedPtrRet {
    fn drop(&mut self) {
        if self.owner != 0 { unsafe { release_shared(self.owner) }; }
    }
}

pub unsafe fn vec_begin(ptr: *const u8) -> *const u8 {
    unsafe { ptr.cast::<*const u8>().read() }
}

pub unsafe fn vec_len(ptr: *const u8, elem_size: usize) -> usize {
    let begin = unsafe { vec_begin(ptr) };
    let end = unsafe { ptr.add(8).cast::<usize>().read() };
    if begin.is_null() { return 0; }
    end.saturating_sub(begin as usize) / elem_size
}

const _: () = assert!(size_of::<LibcppString>() >= 4 * size_of::<usize>() && size_of::<NativeVec<u8>>() == 24);
