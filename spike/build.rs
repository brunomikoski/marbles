use std::ffi::{c_char, c_void, CStr};
use std::path::PathBuf;
use std::ptr::{null, null_mut};

const OPTIMIZE: u32 = 1 << 15;

#[repr(C)]
struct BlobVtbl {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_buffer_pointer: unsafe extern "system" fn(*mut c_void) -> *const u8,
    get_buffer_size: unsafe extern "system" fn(*mut c_void) -> usize,
}

#[repr(C)]
struct Blob {
    vtbl: *const BlobVtbl,
}

impl Blob {
    unsafe fn bytes(&self) -> &[u8] {
        let ptr = ((*self.vtbl).get_buffer_pointer)((self as *const Blob).cast_mut().cast());
        let len = ((*self.vtbl).get_buffer_size)((self as *const Blob).cast_mut().cast());
        std::slice::from_raw_parts(ptr, len)
    }
}

struct OwnedBlob(*mut Blob);

impl OwnedBlob {
    fn bytes(&self) -> &[u8] {
        unsafe { (*self.0).bytes() }
    }
}

impl Drop for OwnedBlob {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ((*(*self.0).vtbl).release)(self.0.cast());
            }
        }
    }
}

#[link(name = "d3dcompiler")]
extern "system" {
    fn D3DCompile(
        src_data: *const u8,
        src_data_size: usize,
        source_name: *const c_char,
        defines: *const c_void,
        include: *const c_void,
        entrypoint: *const c_char,
        target: *const c_char,
        flags1: u32,
        flags2: u32,
        code: *mut *mut Blob,
        error_msgs: *mut *mut Blob,
    ) -> i32;
}

fn compile(source: &[u8], entry: &CStr, target: &CStr) -> Vec<u8> {
    let mut code = null_mut();
    let mut errors = null_mut();
    let hr = unsafe {
        D3DCompile(
            source.as_ptr(),
            source.len(),
            c"refract.hlsl".as_ptr(),
            null(),
            null(),
            entry.as_ptr(),
            target.as_ptr(),
            OPTIMIZE,
            0,
            &mut code,
            &mut errors,
        )
    };
    let error_blob = if errors.is_null() { None } else { Some(OwnedBlob(errors)) };
    if hr < 0 {
        let detail = error_blob.as_ref().map(|b| String::from_utf8_lossy(b.bytes()).into_owned()).unwrap_or_default();
        panic!("D3DCompile failed (0x{:08X}): {detail}", hr as u32);
    }
    let code_blob = OwnedBlob(code);
    code_blob.bytes().to_vec()
}

fn main() {
    println!("cargo:rerun-if-changed=src/refract.hlsl");
    let source = std::fs::read("src/refract.hlsl").expect("read src/refract.hlsl");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("vs.dxbc"), compile(&source, c"vs", c"vs_5_0")).expect("write vs.dxbc");
    std::fs::write(out.join("ps.dxbc"), compile(&source, c"ps", c"ps_5_0")).expect("write ps.dxbc");
}
