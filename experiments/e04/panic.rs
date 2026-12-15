// Test-only entry callback compiled with the embedded runtime's abort policy.
#[unsafe(no_mangle)]
pub extern "C" fn panic_entry(_: *mut std::ffi::c_void, _: *mut std::ffi::c_void) -> i32 {
    panic!("E-04 deliberate panic");
}
