//! Layout mirrors for the libc++ types the game library passes across the
//! boundary (Android NDK libc++): `std::string`, `std::vector`,
//! `std::map` (__tree), `std::deque`, and nlohmann::json values. All reads
//! are raw-memory interpretations of objects owned by the game library;
//! fabricated objects (strings, json) handed to the game are leaked or
//! destroyed through the manual destroy helpers below.

use std::ffi::{c_char, c_void};
use std::sync::OnceLock;

#[link(name = "dl")]
unsafe extern "C" {
    #[link_name = "_Znwm"]
    fn operator_new_throws(size: usize) -> *mut c_void;
    #[link_name = "_ZdlPv"]
    fn operator_delete(ptr: *mut c_void);
    #[link_name = "_ZNSt6__ndk112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEED1Ev"]
    fn string_dtor(this: *mut c_void);
}

pub fn alloc_bytes(size: usize) -> *mut u8 {
    unsafe { operator_new_throws(size) as *mut u8 }
}

pub fn free_bytes(ptr: *mut u8) {
    unsafe { operator_delete(ptr as *mut c_void) };
}

/// libc++ std::string (default layout): __rel is_long is bit 0 of
/// word 0. Short strings store (len << 1) in byte 0 and payload in
/// bytes 1..24 (len <= 22). Long strings: word0 = (cap << 1) | 1,
/// word1 = size, word2 = data pointer.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LibcppString {
    words: [u64; 3],
}

impl LibcppString {
    pub const ZERO: Self = Self { words: [0; 3] };

    pub fn null() -> Self {
        Self::ZERO
    }

    /// Reads the string at `ptr` (may be null -> empty).
    pub unsafe fn read_ptr(ptr: *const u8) -> String {
        if ptr.is_null() {
            return String::new();
        }
        unsafe { Self::read_at(ptr) }
    }

    pub unsafe fn read_at(ptr: *const u8) -> String {
        let words = unsafe { std::slice::from_raw_parts(ptr as *const u64, 3) };
        if words[0] & 1 != 0 {
            let size = words[1] as usize;
            let data = words[2] as *const u8;
            if data.is_null() || size > (1 << 26) {
                return String::new();
            }
            let bytes = unsafe { std::slice::from_raw_parts(data, size) };
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            let len = ((words[0] & 0xff) >> 1) as usize;
            let bytes = unsafe { std::slice::from_raw_parts(ptr.add(1), len.min(22)) };
            String::from_utf8_lossy(bytes).into_owned()
        }
    }

    /// Writes a fabricated string into 24 bytes at `dst`.
    pub unsafe fn write_into(dst: *mut u8, value: &str) {
        let bytes = value.as_bytes();
        unsafe {
            std::ptr::write_bytes(dst, 0, 24);
            if bytes.len() <= 22 {
                *dst = ((bytes.len() as u8) << 1);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.add(1), bytes.len());
            } else {
                let heap = alloc_bytes(bytes.len() + 1);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), heap, bytes.len());
                *heap.add(bytes.len()) = 0;
                let words = std::slice::from_raw_parts_mut(dst as *mut u64, 3);
                words[0] = (((bytes.len() as u64 + 16) << 1) | 1);
                words[1] = bytes.len() as u64;
                words[2] = heap as u64;
            }
        }
    }

    /// Heap-allocates a fabricated string (24-byte object) for passing by
    /// value/reference. Caller owns it: when passed by value to the game,
    /// the callee's copy owns the payload; the 24-byte box itself is
    /// leaked by design (tiny, call-frequency bounded).
    pub fn fabricate(value: &str) -> *mut u8 {
        let boxed = alloc_bytes(24);
        unsafe { Self::write_into(boxed, value) };
        boxed
    }

    /// Destroys the string object at `ptr` (calls the libc++ destructor).
    pub unsafe fn destroy_at(ptr: *mut u8) {
        if !ptr.is_null() {
            unsafe { string_dtor(ptr as *mut c_void) };
        }
    }
}

/// std::string_view { const char* data; size_t size; }
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LibcppStringView {
    pub data: *const c_char,
    pub len: usize,
}

impl LibcppStringView {
    pub fn new(value: &str) -> Self {
        Self {
            data: value.as_ptr() as *const c_char,
            len: value.len(),
        }
    }

    pub fn empty() -> Self {
        Self {
            data: std::ptr::null(),
            len: 0,
        }
    }
}

/// By-value return mirror for std::vector<T> (24 bytes, returned
/// indirectly per AAPCS64) and std::shared_ptr (returned in a 24-byte
/// slot; only the first 16 bytes are written by the callee).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VecMirror {
    pub begin: usize,
    pub end: usize,
    pub cap_end: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SharedPtrRet {
    pub words: [usize; 3],
}

/// std::vector<T> { T* begin; T* end; T* end_cap; }
pub unsafe fn vec_begin(ptr: *const u8) -> *const u8 {
    unsafe { *(ptr as *const *const u8) }
}

pub unsafe fn vec_end(ptr: *const u8) -> *const u8 {
    unsafe { *(ptr.add(8) as *const *const u8) }
}

pub unsafe fn vec_len(ptr: *const u8, elem_size: usize) -> usize {
    let begin = unsafe { vec_begin(ptr) };
    let end = unsafe { vec_end(ptr) };
    if begin.is_null() || end.is_null() || elem_size == 0 {
        return 0;
    }
    (end as usize).saturating_sub(begin as usize) / elem_size
}

/// libc++ __tree (std::map) iteration. Object layout:
/// [0] begin node ptr, [8] end node __left_ (root), [16] size.
/// Node: [0] left, [8] right, [16] parent, [24] is_black, [32] value.
pub struct TreeIter {
    end_node: usize,
    current: usize,
    remaining: usize,
}

impl TreeIter {
    pub unsafe fn new(tree: *const u8) -> Self {
        let begin = unsafe { *(tree as *const usize) };
        let size = unsafe { *(tree.add(16) as *const usize) };
        Self {
            end_node: tree as usize + 8,
            current: begin,
            remaining: size,
        }
    }

    fn step(&mut self) -> Option<usize> {
        if self.current == 0 || self.current == self.end_node || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        let node = self.current;
        let right = unsafe { *(node as *const usize).add(1) };
        if right != 0 {
            let mut next = right;
            loop {
                let left = unsafe { *(next as *const usize) };
                if left == 0 {
                    break;
                }
                next = left;
            }
            self.current = next;
        } else {
            let mut cur = node;
            loop {
                let parent = unsafe { *(cur as *const usize).add(2) };
                if parent == 0 || parent == self.end_node {
                    self.current = self.end_node;
                    break;
                }
                let parent_right = unsafe { *(parent as *const usize).add(1) };
                if cur != parent_right {
                    self.current = parent;
                    break;
                }
                cur = parent;
            }
        }
        Some(node)
    }
}

impl Iterator for TreeIter {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        self.step()
    }
}

/// Value offset inside a __tree_node for std::map<K, V> pair.
pub const TREE_VALUE_OFF: usize = 32;

// ---------------------------------------------------------------------------
// nlohmann::json: basic_json_data { uint8_t m_type; padding; union (8B) }
// followed by an empty allocator member. sizeof(json) == 24, union at +8.

pub const JSON_NULL: u8 = 0;
pub const JSON_OBJECT: u8 = 1;
pub const JSON_ARRAY: u8 = 2;
pub const JSON_STRING: u8 = 3;
pub const JSON_BOOLEAN: u8 = 4;
pub const JSON_NUMBER_INTEGER: u8 = 5;
pub const JSON_NUMBER_UNSIGNED: u8 = 6;
pub const JSON_NUMBER_FLOAT: u8 = 7;
pub const JSON_BINARY: u8 = 8;

pub const JSON_SIZE: usize = 24;

#[derive(Clone)]
pub struct JsonBuf(pub [u8; 32]);

impl JsonBuf {
    pub fn zeroed() -> Self {
        Self([0u8; 32])
    }

    pub fn boxed_zeroed() -> Box<Self> {
        Box::new(Self::zeroed())
    }

    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0.as_mut_ptr()
    }

    pub fn as_ptr(&self) -> *const u8 {
        self.0.as_ptr()
    }

    pub fn type_id(&self) -> u8 {
        self.0[0]
    }

    pub fn set_type(&mut self, ty: u8) {
        self.0[0] = ty;
    }

    pub fn bool_value(&self) -> bool {
        self.0[8] != 0
    }

    pub fn int_value(&self) -> i64 {
        i64::from_le_bytes(self.0[8..16].try_into().unwrap())
    }

    pub fn uint_value(&self) -> u64 {
        u64::from_le_bytes(self.0[8..16].try_into().unwrap())
    }

    pub fn float_value(&self) -> f64 {
        f64::from_le_bytes(self.0[8..16].try_into().unwrap())
    }

    pub fn ptr_value(&self) -> usize {
        usize::from_le_bytes(self.0[8..16].try_into().unwrap())
    }

    pub fn set_scalar_u64(&mut self, ty: u8, bits: u64) {
        self.set_type(ty);
        self.0[8..16].copy_from_slice(&bits.to_le_bytes());
    }

    pub fn set_ptr(&mut self, ty: u8, ptr: usize) {
        self.set_scalar_u64(ty, ptr as u64);
    }
}

pub fn read_json(buf: *const u8) -> serde_json::Value {
    if buf.is_null() {
        return serde_json::Value::Null;
    }
    let view = unsafe { std::slice::from_raw_parts(buf, JSON_SIZE) };
    let ty = view[0];
    let union_ptr = usize::from_le_bytes(view[8..16].try_into().unwrap());
    match ty {
        JSON_OBJECT => {
            let mut map = serde_json::Map::new();
            if union_ptr != 0 {
                let mut iter = unsafe { TreeIter::new(union_ptr as *const u8) };
                while let Some(node) = iter.next() {
                    let key = unsafe { LibcppString::read_at((node + TREE_VALUE_OFF) as *const u8) };
                    let value = read_json((node + TREE_VALUE_OFF + 24) as *const u8);
                    map.insert(key, value);
                }
            }
            serde_json::Value::Object(map)
        }
        JSON_ARRAY => {
            let mut items = Vec::new();
            if union_ptr != 0 {
                let begin = unsafe { vec_begin(union_ptr as *const u8) };
                let len = unsafe { vec_len(union_ptr as *const u8, JSON_SIZE) };
                for i in 0..len {
                    items.push(read_json(unsafe { begin.add(i * JSON_SIZE) }));
                }
            }
            serde_json::Value::Array(items)
        }
        JSON_STRING => {
            if union_ptr == 0 {
                serde_json::Value::String(String::new())
            } else {
                serde_json::Value::String(unsafe {
                    LibcppString::read_at(union_ptr as *const u8)
                })
            }
        }
        JSON_BOOLEAN => serde_json::Value::Bool(view[8] != 0),
        JSON_NUMBER_INTEGER => serde_json::Value::Number(
            i64::from_le_bytes(view[8..16].try_into().unwrap()).into(),
        ),
        JSON_NUMBER_UNSIGNED => serde_json::Value::Number(
            u64::from_le_bytes(view[8..16].try_into().unwrap()).into(),
        ),
        JSON_NUMBER_FLOAT => {
            let value = f64::from_le_bytes(view[8..16].try_into().unwrap());
            serde_json::Number::from_f64(value)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null)
        }
        _ => serde_json::Value::Null,
    }
}

/// Manually destroys a json value (the nlohmann destructor is inlined in
/// the game build and has no out-of-line symbol): frees owned string /
/// array / object payloads through their libc++ destructors.
pub unsafe fn destroy_json(buf: *const u8) {
    if buf.is_null() {
        return;
    }
    let ty = unsafe { *buf };
    let union_ptr = unsafe {
        usize::from_le_bytes(
            std::slice::from_raw_parts(buf.add(8), 8)
                .try_into()
                .unwrap(),
        )
    };
    match ty {
        JSON_STRING => {
            if union_ptr != 0 {
                unsafe {
                    LibcppString::destroy_at(union_ptr as *mut u8);
                    free_bytes(union_ptr as *mut u8);
                }
            }
        }
        JSON_ARRAY => {
            if union_ptr != 0 {
                let begin = unsafe { vec_begin(union_ptr as *const u8) };
                let len = unsafe { vec_len(union_ptr as *const u8, JSON_SIZE) };
                for i in 0..len {
                    unsafe { destroy_json(begin.add(i * JSON_SIZE)) };
                }
                if !begin.is_null() {
                    free_bytes(begin as *mut u8);
                }
                free_bytes(union_ptr as *mut u8);
            }
        }
        JSON_OBJECT => {
            if union_ptr != 0 {
                let mut nodes = Vec::new();
                let mut iter = unsafe { TreeIter::new(union_ptr as *const u8) };
                while let Some(node) = iter.next() {
                    nodes.push(node);
                }
                for node in nodes {
                    unsafe {
                        LibcppString::destroy_at((node + TREE_VALUE_OFF) as *mut u8);
                        destroy_json((node + TREE_VALUE_OFF + 24) as *const u8);
                        free_bytes(node as *mut u8);
                    }
                }
                free_bytes(union_ptr as *mut u8);
            }
        }
        _ => {}
    }
}

/// Fabricates a json value from a serde Value. Allocations are either
/// owned by the json (destroyable via destroy_json) or, for the map
/// object itself, a manually built degenerate __tree (see notes in
/// build_json_object). Returns a heap JsonBuf the caller must destroy
/// with destroy_json after use.
pub fn fabricate_json(value: &serde_json::Value) -> Box<JsonBuf> {
    let mut buf = JsonBuf::boxed_zeroed();
    match value {
        serde_json::Value::Null => {}
        serde_json::Value::Bool(b) => buf.set_scalar_u64(JSON_BOOLEAN, *b as u64),
        serde_json::Value::Number(number) => {
            if number.is_u64() {
                buf.set_scalar_u64(JSON_NUMBER_UNSIGNED, number.as_u64().unwrap_or(0));
            } else if let Some(i) = number.as_i64() {
                buf.set_scalar_u64(JSON_NUMBER_INTEGER, i as u64);
            } else if let Some(f) = number.as_f64() {
                buf.set_scalar_u64(JSON_NUMBER_FLOAT, f.to_bits());
            }
        }
        serde_json::Value::String(text) => {
            let string_ptr = LibcppString::fabricate(text);
            buf.set_ptr(JSON_STRING, string_ptr as usize);
        }
        serde_json::Value::Array(items) => {
            if items.is_empty() {
                let storage = alloc_bytes(0);
                let vector = alloc_bytes(24);
                unsafe {
                    let words = std::slice::from_raw_parts_mut(vector as *mut u64, 3);
                    words[0] = storage as u64;
                    words[1] = storage as u64;
                    words[2] = storage as u64;
                }
                buf.set_ptr(JSON_ARRAY, vector as usize);
            } else {
                let storage = alloc_bytes(items.len() * JSON_SIZE);
                for (i, item) in items.iter().enumerate() {
                    let element = fabricate_json(item);
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            element.0.as_ptr(),
                            storage.add(i * JSON_SIZE),
                            JSON_SIZE,
                        );
                    }
                    std::mem::forget(element);
                }
                let vector = alloc_bytes(24);
                unsafe {
                    let words = std::slice::from_raw_parts_mut(vector as *mut u64, 3);
                    words[0] = storage as u64;
                    words[1] = (storage as usize + items.len() * JSON_SIZE) as u64;
                    words[2] = words[1];
                }
                buf.set_ptr(JSON_ARRAY, vector as usize);
            }
        }
        serde_json::Value::Object(map) => {
            let object_ptr = build_json_object(map);
            buf.set_ptr(JSON_OBJECT, object_ptr as usize);
        }
    }
    buf
}

/// Builds a libc++ std::map<string, json> object holding `map`'s entries
/// as a degenerate (sorted-linked) __tree: nodes sorted by key chained
/// through left pointers with parent pointers set, root = last node,
/// begin = first node, end node sentinel at object+8. Search (used by
/// nlohmann find/get) only walks children by key comparison, and
/// iteration uses parent pointers, so no balancing is required.
fn build_json_object(map: &serde_json::Map<String, serde_json::Value>) -> *mut u8 {
    // std::map object: __tree { begin@0, end.__left_(root)@8, size@16 }
    let object = alloc_bytes(24);
    unsafe { std::ptr::write_bytes(object, 0, 24) };
    if map.is_empty() {
        return object;
    }
    let mut entries: Vec<(&String, &serde_json::Value)> = map.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    // node: left@0 right@8 parent@16 is_black@24 value@32 (string@32, json@56), node size 80
    const NODE_SIZE: usize = 80;
    let mut nodes: Vec<*mut u8> = Vec::new();
    for (key, value) in &entries {
        let node = alloc_bytes(NODE_SIZE);
        unsafe { std::ptr::write_bytes(node, 0, NODE_SIZE) };
        unsafe { LibcppString::write_into(node.add(TREE_VALUE_OFF), key) };
        let element = fabricate_json(value);
        unsafe {
            std::ptr::copy_nonoverlapping(
                element.0.as_ptr(),
                node.add(TREE_VALUE_OFF + 24),
                JSON_SIZE,
            );
        }
        std::mem::forget(element);
        nodes.push(node);
    }
    for (i, node) in nodes.iter().enumerate() {
        unsafe {
            let left = if i + 1 < nodes.len() {
                nodes[i + 1] as usize
            } else {
                0
            };
            let parent = if i == 0 {
                object as usize + 8
            } else {
                (nodes[i - 1] as usize) + 0
            };
            // parent of first node is the end sentinel; others chain upward
            let words = std::slice::from_raw_parts_mut(*node as *mut u64, 4);
            words[0] = left as u64;
            words[1] = 0;
            words[2] = parent as u64;
            *node.add(24) = 1; // is_black
        }
    }
    // Root is the last node; its parent must be the end sentinel so
    // successor traversal terminates there.
    let last = nodes[nodes.len() - 1];
    unsafe {
        let words = std::slice::from_raw_parts_mut(last as *mut u64, 4);
        words[2] = (object as usize + 8) as u64;
        let header = std::slice::from_raw_parts_mut(object as *mut usize, 3);
        header[0] = nodes[0] as usize;
        header[1] = last as usize;
        header[2] = nodes.len();
    }
    object
}

/// Destroys a fabricated json and frees its buffer box.
pub unsafe fn destroy_fabricated(buf: Box<JsonBuf>) {
    let ptr = Box::into_raw(buf) as *mut u8;
    unsafe { destroy_json(ptr) };
    unsafe { free_bytes(ptr) };
}

pub fn operator_delete_fn() -> usize {
    static ADDR: OnceLock<usize> = OnceLock::new();
    *ADDR.get_or_init(|| operator_delete as usize)
}

pub fn string_dtor_fn() -> usize {
    static ADDR: OnceLock<usize> = OnceLock::new();
    *ADDR.get_or_init(|| string_dtor as usize)
}
