//! Minimal C AST types for the Aaron C emitter.
//!
//! T01 scaffold — stubs only. The full emitter (C11 source with explicit
//! parentheses, widened temporaries, `_Static_assert` guards and source-map
//! comments) is defined in T07.
//!
//! Design constraints enforced from T07 onward:
//! - Operator grouping is preserved via explicit parentheses — never reassociated.
//! - Widening happens before arithmetic; saturation/clamping before narrowing.
//! - Type conversions are explicit at every type boundary.
//! - Every emitted statement carries a `ModelSourceRef` comment in source maps.

use crate::schema::types::StableId;

// ---------------------------------------------------------------------------
// Source-map reference
// ---------------------------------------------------------------------------

/// Back-reference to the model element that produced a C AST node.
/// Printed as `/* aaron:<block_id>[:<port_id>] */` in source maps.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelSourceRef {
    pub block_id: StableId,
    pub port_id: Option<StableId>,
}

// ---------------------------------------------------------------------------
// C types (P1 target types + widened intermediates)
// ---------------------------------------------------------------------------

/// C types used in P1 emission.
#[derive(Debug, Clone, PartialEq)]
pub enum CType {
    /// `bool` from `<stdbool.h>`
    Bool,
    /// `int16_t` from `<stdint.h>`
    Int16,
    /// `uint8_t` from `<stdint.h>`
    Uint8,
    /// `int32_t`: safe widened intermediate for Add/Subtract on `i16`.
    Int32,
    /// `uint32_t`: safe widened intermediate for `u8` operations.
    Uint32,
    /// `void`
    Void,
    /// `T *`
    Ptr(Box<CType>),
    /// `const T *`
    ConstPtr(Box<CType>),
}

// ---------------------------------------------------------------------------
// C operators
// ---------------------------------------------------------------------------

/// C binary operators (P1 subset).
#[derive(Debug, Clone, PartialEq)]
pub enum CBinOp {
    Add,
    Sub,
    BitAnd,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LogAnd,
    LogOr,
}

/// C unary operators (P1 subset).
#[derive(Debug, Clone, PartialEq)]
pub enum CUnOp {
    Neg,
    LogNot,
    BitNot,
}

// ---------------------------------------------------------------------------
// C expressions
// ---------------------------------------------------------------------------

/// A C expression node.
///
/// Printer invariant (enforced in T07): `BinOp` nodes are always wrapped in
/// explicit parentheses; `Cast` nodes always carry a source-map annotation.
#[derive(Debug, Clone, PartialEq)]
pub enum CExpr {
    /// Variable or parameter name.
    Ident(String),
    /// Integer literal (fits i64 for all P1 types).
    IntLit(i64),
    /// Boolean literal.
    BoolLit(bool),
    /// Explicit cast: `(DestType)operand`.
    Cast(CType, Box<CExpr>),
    /// Binary operation. Printer wraps in explicit parens to preserve grouping.
    BinOp(CBinOp, Box<CExpr>, Box<CExpr>),
    /// Unary operation.
    UnOp(CUnOp, Box<CExpr>),
    /// Function call.
    Call(String, Vec<CExpr>),
    /// Annotation: wraps an expression with a source-map reference.
    Annotated(ModelSourceRef, Box<CExpr>),
}

// ---------------------------------------------------------------------------
// C statements
// ---------------------------------------------------------------------------

/// A C local variable declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct CVarDecl {
    pub ty: CType,
    pub name: String,
    pub init: Option<CExpr>,
    pub source_ref: Option<ModelSourceRef>,
}

/// A C statement node.
#[derive(Debug, Clone, PartialEq)]
pub enum CStmt {
    /// Local variable declaration with optional initializer.
    Decl(CVarDecl),
    /// Assignment: `lhs = rhs;`
    Assign(CExpr, CExpr),
    /// Return statement.
    Return(Option<CExpr>),
    /// Compound block `{ ... }`
    Block(Vec<CStmt>),
    /// C11 `_Static_assert(condition, "message");`
    StaticAssert(CExpr, String),
    /// Source-map comment `/* aaron:<ref> */`. Emits no executable code.
    SourceComment(String, Option<ModelSourceRef>),
}

// ---------------------------------------------------------------------------
// C declarations (top-level)
// ---------------------------------------------------------------------------

/// A C function parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct CParam {
    pub name: String,
    pub ty: CType,
}

/// A C function declaration or definition.
#[derive(Debug, Clone, PartialEq)]
pub struct CFunctionDecl {
    pub return_type: CType,
    pub name: String,
    pub params: Vec<CParam>,
    /// `None` = declaration only (goes in header); `Some` = definition (goes in source).
    pub body: Option<Vec<CStmt>>,
    pub source_ref: Option<ModelSourceRef>,
}

/// A C struct declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct CStructDecl {
    pub name: String,
    pub fields: Vec<(String, CType)>,
    pub source_ref: Option<ModelSourceRef>,
}

/// A top-level C declaration.
#[derive(Debug, Clone, PartialEq)]
pub enum CDecl {
    /// `#include <name>` (system) or `#include "name"` (local).
    Include { name: String, system: bool },
    /// `#ifndef GUARD\n#define GUARD` ... `#endif`
    HeaderGuard(String),
    /// `typedef src_type alias_name;`
    TypeAlias { alias: String, ty: CType },
    /// Struct declaration.
    Struct(CStructDecl),
    /// Function declaration or definition.
    Function(CFunctionDecl),
    /// `_Static_assert(condition, "message");`
    StaticAssert(CExpr, String),
}
