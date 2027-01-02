//! Python resolution facts.

pub(crate) mod accessors;
pub(crate) mod attribute_access;
pub(crate) mod bare_import;
mod class_lineage;
mod class_slots;
pub(crate) mod constructors;
pub(crate) mod local_names;

#[cfg(test)]
#[path = "python/accessors_tests.rs"]
mod accessors_tests;
#[cfg(test)]
#[path = "python/attribute_access_r1_tests.rs"]
mod attribute_access_r1_tests;
#[cfg(test)]
#[path = "python/attribute_access_r2_tests.rs"]
mod attribute_access_r2_tests;
#[cfg(test)]
#[path = "python/attribute_access_tests.rs"]
mod attribute_access_tests;
#[cfg(test)]
#[path = "python/bare_import_census_tests.rs"]
mod bare_import_census_tests;
#[cfg(test)]
#[path = "python/bare_import_r2_tests.rs"]
mod bare_import_r2_tests;
#[cfg(test)]
#[path = "python/bare_import_r3_tests.rs"]
mod bare_import_r3_tests;
#[cfg(test)]
#[path = "python/bare_import_review_tests.rs"]
mod bare_import_review_tests;
#[cfg(test)]
#[path = "python/bare_import_tests.rs"]
mod bare_import_tests;
#[cfg(test)]
#[path = "python/local_names_tests.rs"]
mod local_names_tests;

#[cfg(test)]
#[path = "python/constructor_tests.rs"]
mod constructor_tests;
#[cfg(test)]
#[path = "python/module_calls_tests.rs"]
mod module_calls_tests;
#[cfg(test)]
#[path = "python/name_reads_tests.rs"]
mod name_reads_tests;
#[cfg(test)]
#[path = "python/overload_stubs_tests.rs"]
mod overload_stubs_tests;

#[cfg(test)]
mod class_method_tests;

#[cfg(test)]
mod super_call_tests;
