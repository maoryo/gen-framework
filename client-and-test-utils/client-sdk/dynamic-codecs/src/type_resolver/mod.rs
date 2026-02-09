mod resolved_type;
mod resolver;

pub(crate) use resolved_type::{
    ResolvedEnumFields, ResolvedEnumVariant, ResolvedStructField, ResolvedTypeTree,
};
pub(crate) use resolver::TypeResolver;

#[cfg(test)]
mod tests;
