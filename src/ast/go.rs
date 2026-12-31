//! Go parts of `ParsedFile`.

pub(crate) mod boundary_cert;
pub(crate) mod declared_local;
mod direct_stores;
pub(crate) mod field_only_formal;
pub(crate) mod import_specs;
mod imports;
pub(crate) mod package_values;
pub(crate) mod qualifier_scope;
mod receiver_scope;
pub(crate) mod registration;
mod returned_field;
pub(in crate::ast) mod wrapped_value;

#[cfg(test)]
mod boundary_cert_tests;
#[cfg(test)]
mod import_specs_tests;
#[cfg(test)]
mod qualifier_scope_batch_tests;
#[cfg(test)]
mod qualifier_scope_boundary_tests;
#[cfg(test)]
mod qualifier_scope_comment_tests;
#[cfg(test)]
mod qualifier_scope_header_tests;
#[cfg(test)]
mod qualifier_scope_tests;
#[cfg(test)]
mod qualifier_scope_validity_tests;
