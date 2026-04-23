pub mod params;
pub mod decode;
pub mod export;
pub mod opcode;
pub mod save;
pub mod xmp;

pub mod bindings {
	#![allow(dead_code)]
	#![allow(non_upper_case_globals)]
	#![allow(non_camel_case_types)]
	#![allow(non_snake_case)]
	#![allow(unused_imports)]
	#![allow(clashing_extern_declarations)]
	#![allow(improper_ctypes)]
	#![allow(improper_ctypes_definitions)]
	#![allow(unnecessary_transmutes)]
	include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

pub use params::DevelopParams;
pub use params::{ExportFormat, ExportParams};
#[allow(unused_imports)]
pub use params::WhiteBalance;
