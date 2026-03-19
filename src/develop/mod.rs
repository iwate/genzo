pub mod params;
pub mod decode;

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
