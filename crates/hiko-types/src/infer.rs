use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use hiko_syntax::ast::*;
use hiko_syntax::intern::{StringInterner, Symbol};
use hiko_syntax::span::Span;

use crate::exhaustive::{self, TypeInfo, record_sort_work};
use crate::ty::{Scheme, Type};

mod interface;
pub use interface::SourceInterface;

// ── Errors ───────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
enum WorkConstruct {
    Inference,
    Pattern,
    Alias,
}

#[derive(Clone, Copy, Debug)]
struct WorkContext {
    construct: WorkConstruct,
    span: Span,
}

// ── Warnings ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Warning {
    pub message: String,
    pub span: Span,
}

// ── Inference context ────────────────────────────────────────────────

/// Lookup state for a source, separate from the compilation's type-variable
/// arena and cumulative work budget. Moving this state does not copy or reset
/// substitutions, levels, fresh IDs or work. Import publication must still
/// select the source's public exports; a saved namespace is not an interface.
#[derive(Debug)]
pub struct SourceNames {
    scopes: Vec<HashMap<String, Scheme>>,
    constructors: HashMap<String, Scheme>,
    type_arities: HashMap<String, usize>,
    opaque_types: Vec<String>,
    /// Name -> (parameters, arrow row variable, body).
    type_aliases: HashMap<String, (Vec<u32>, Option<u32>, Type)>,
    /// Signature abstract type -> its locally visible implementation name.
    abstract_impls: HashMap<String, String>,
    constructor_tags: HashMap<String, u16>,
    constructor_aliases: HashMap<String, String>,
    effect_sigs: HashMap<String, (Type, Type)>,
    /// Source-local declaration identity: a later private effect with the
    /// same spelling must not replace the public declaration's interface.
    effect_declarations: HashMap<Span, (Type, Type)>,
    source_id: Option<u64>,
    canonical_option: bool,
    runtime_module: Option<hiko_builtin_meta::InternalBuiltinModule>,
    type_identities: HashMap<String, String>,
    value_origins: HashMap<String, u64>,
    type_origins: HashMap<String, u64>,
    effect_origins: HashMap<String, u64>,
    basis_values: HashSet<String>,
}

impl Default for SourceNames {
    fn default() -> Self {
        let mut type_arities = HashMap::new();
        let mut type_identities = HashMap::new();
        for (source, key, arity) in [("List", "list", 1), ("Pid", "pid", 1)].into_iter().chain(
            hiko_builtin_meta::runtime_type_arities()
                .map(|(key, arity)| (hiko_builtin_meta::runtime_source_type_name(key), key, arity)),
        ) {
            type_arities.insert(source.into(), arity);
            type_identities.insert(source.into(), key.into());
        }
        Self {
            scopes: vec![HashMap::new()],
            constructors: HashMap::new(),
            type_arities,
            opaque_types: Vec::new(),
            type_aliases: HashMap::new(),
            abstract_impls: HashMap::new(),
            constructor_tags: HashMap::new(),
            constructor_aliases: HashMap::new(),
            effect_sigs: HashMap::new(),
            effect_declarations: HashMap::new(),
            source_id: None,
            canonical_option: false,
            runtime_module: None,
            type_identities,
            value_origins: HashMap::new(),
            type_origins: HashMap::new(),
            effect_origins: HashMap::new(),
            basis_values: HashSet::new(),
        }
    }
}

/// What inference records for codegen, keyed by span within one source.
#[derive(Debug, Default)]
pub struct CodegenFacts {
    /// Resolved operand types of overloaded operators.
    pub expr_types: HashMap<Span, Type>,
    /// The product slot each record projection reads.
    pub projection_slots: HashMap<Span, usize>,
}

/// Syntax available at a type comparison, used only after a record mismatch.
#[derive(Clone, Copy)]
enum RecordSite<'a> {
    Expr(&'a Expr),
    Pat(&'a Pat),
    Type(&'a TypeExpr),
}

impl<'a> RecordSite<'a> {
    fn span(self) -> Span {
        match self {
            Self::Expr(expr) => expr.span,
            Self::Pat(pat) => pat.span,
            Self::Type(ty) => ty.span,
        }
    }

    fn field(self, name: &str, interner: &StringInterner) -> Option<(Span, Self)> {
        fn find<'a, T>(
            fields: &'a [RecordField<T>],
            name: &str,
            interner: &StringInterner,
        ) -> Option<&'a RecordField<T>> {
            fields.iter().find(|f| interner.resolve(f.label) == name)
        }
        match self {
            Self::Expr(expr) => match &expr.kind {
                ExprKind::Record(fields) => {
                    let f = find(fields, name, interner)?;
                    Some((f.label_span, Self::Expr(&f.value)))
                }
                ExprKind::Paren(inner) | ExprKind::Ann(inner, _) => {
                    Self::Expr(inner).field(name, interner)
                }
                _ => None,
            },
            Self::Pat(pat) => match &pat.kind {
                PatKind::Record(fields) => {
                    let f = find(fields, name, interner)?;
                    Some((f.label_span, Self::Pat(&f.value)))
                }
                PatKind::Paren(inner) => Self::Pat(inner).field(name, interner),
                PatKind::Ann(inner, annotation) => Self::Pat(inner)
                    .field(name, interner)
                    .or_else(|| Self::Type(annotation).field(name, interner)),
                _ => None,
            },
            Self::Type(ty) => match &ty.kind {
                TypeExprKind::Record(fields) => {
                    let f = find(fields, name, interner)?;
                    Some((f.label_span, Self::Type(&f.value)))
                }
                TypeExprKind::Paren(inner) => Self::Type(inner).field(name, interner),
                _ => None,
            },
        }
    }
}

/// The path is collected from the failing field outwards, only on error.
enum RecordMismatch {
    Label(String),
    Value(String),
}

pub struct InferCtx {
    subst: HashMap<u32, Type>,
    next_var: u32,
    /// Diagnostic names are session metadata, not source-visible bindings.
    source_labels: HashMap<u64, String>,
    extension_type_names: HashMap<String, String>,
    names: SourceNames,
    /// The level of each type variable, indexed by its id: the let-nesting
    /// depth of the outermost binding whose type may mention it.
    /// Generalization takes the variables above the current level (Rémy's
    /// levels, as in OCaml), so it never walks the environment.
    levels: Vec<u32>,
    /// The current level: [`TOP_LEVEL`] between top-level declarations, one
    /// more inside each let-bound right-hand side.
    level: u32,
    /// Type name -> constructors for exhaustiveness, retained with the
    /// compilation rather than the active source's lookup aliases.
    datatype_constructors: HashMap<String, Vec<(String, usize)>>,
    /// Accumulated warnings (redundant clauses, etc.)
    pub warnings: Vec<Warning>,
    pub codegen: CodegenFacts,
    /// Overloaded operators whose operand type is not known yet. See
    /// [`InferCtx::finish_overloads`].
    pending: Vec<PendingOverload>,
    /// How many `infer_decl` calls are active; 0 between top-level declarations.
    decl_depth: u32,
    /// String interner for resolving symbols in the AST.
    pub interner: StringInterner,
    /// Successfully reserved work units. See [`DEFAULT_MAX_TYPE_WORK`].
    work: Cell<u64>,
    max_work: u64,
    work_exhausted: Cell<bool>,
    work_context: Cell<Option<WorkContext>>,
    first_work_failure: Cell<Option<WorkContext>>,
}

/// Default cumulative work limit for one compilation: inference/type-copy
/// nodes, pattern/matrix visits and slots, and copied names/labels' bytes.
/// Source-interface copies in inference and codegen use this same budget.
/// Refused reservations do not increment the counter; exhaustion is sticky.
/// Type sizes can grow exponentially in program size
/// (`val x1 = (x0, x0) val x2 = (x1, x1) ...`), so without a bound a small
/// source file can stall the compiler.
pub const DEFAULT_MAX_TYPE_WORK: u64 = 10_000_000;

/// The level of type variables that are never generalized: an effect's
/// result type and the row variables of its payload, shared by every
/// `perform` and handler of the effect.
const NEVER_GENERALIZED: u32 = 0;
/// The level between top-level declarations.
const TOP_LEVEL: u32 = 1;

/// What one type annotation has bound so far: its type variables by name,
/// and the row variable its unmarked arrows share.
#[derive(Default)]
struct Annotation {
    tyvars: HashMap<String, u32>,
    row: Option<u32>,
}

/// A declaration set aside while an imported module is inferred; see
/// [`InferCtx::suspend_declaration`].
pub struct SuspendedDeclaration {
    depth: u32,
    pending: Vec<PendingOverload>,
}

/// An overloaded operator checked while its operand type was still a
/// variable. Later code in the same top-level declaration may decide the
/// type; if nothing has by its end, that is an error.
struct PendingOverload {
    /// The operand type.
    ty: Type,
    op: Overload,
    /// The operator expression: where the resolved type is recorded, and
    /// where an error is reported (for `~`, at its operand).
    span: Span,
}

#[derive(Clone, Copy)]
enum Overload {
    /// Arithmetic or comparison ("arithmetic" or "comparison").
    Numeric(&'static str),
    /// `~`, with its operand's span.
    Neg(Span),
    /// `=` and `<>`: an equality type.
    Equality,
}

impl Overload {
    /// The operand types a numeric operator accepts, by internal name.
    /// Equality has its own check and no such list.
    fn allowed(self) -> &'static [&'static str] {
        match self {
            Overload::Numeric(_) => &["Int", "Float", "Word"],
            Overload::Neg(_) => &["Int", "Float"],
            Overload::Equality => unreachable!("equality accepts any equality type"),
        }
    }

    /// `allowed` as text: "Int, Float or Word".
    fn allowed_text(self) -> String {
        let (last, rest) = self
            .allowed()
            .split_last()
            .expect("a numeric operator accepts a type");
        if rest.is_empty() {
            (*last).to_string()
        } else {
            format!("{} or {last}", rest.join(", "))
        }
    }

    fn name(self) -> &'static str {
        match self {
            Overload::Numeric(kind) => kind,
            Overload::Neg(_) => "~",
            Overload::Equality => "= and <>",
        }
    }
}

impl PendingOverload {
    fn err_span(&self) -> Span {
        match self.op {
            Overload::Neg(operand) => operand,
            _ => self.span,
        }
    }
}

impl Annotation {
    fn with_tyvars(tyvars: HashMap<String, u32>) -> Self {
        Self { tyvars, row: None }
    }
}

struct BuiltinTypeParser<'a> {
    chars: Vec<char>,
    pos: usize,
    vars: HashMap<&'a str, u32>,
    /// The row variable every arrow of the signature shares: no builtin
    /// performs an effect, so a call adds nothing to the caller's row.
    row: u32,
    /// Opaque type names an extension declared, usable like primitives.
    opaque: &'a [String],
}

impl<'a> BuiltinTypeParser<'a> {
    fn new(input: &'a str, vars: HashMap<&'a str, u32>, row: u32, opaque: &'a [String]) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
            vars,
            row,
            opaque,
        }
    }

    fn parse(&mut self) -> Result<Type, String> {
        let ty = self.parse_arrow()?;
        self.skip_ws();
        if self.pos != self.chars.len() {
            return Err(format!("unexpected trailing input at byte {}", self.pos));
        }
        Ok(ty)
    }

    fn parse_arrow(&mut self) -> Result<Type, String> {
        let lhs = self.parse_tuple()?;
        self.skip_ws();
        if self.consume("->") {
            let rhs = self.parse_arrow()?;
            Ok(Type::arrow(lhs, rhs, Type::open_row(self.row)))
        } else {
            Ok(lhs)
        }
    }

    fn parse_tuple(&mut self) -> Result<Type, String> {
        let first = self.parse_app()?;
        let mut elems = vec![first];
        loop {
            self.skip_ws();
            if !self.consume("*") {
                break;
            }
            elems.push(self.parse_app()?);
        }
        if elems.len() == 1 {
            Ok(elems.pop().unwrap())
        } else {
            Ok(Type::Tuple(elems))
        }
    }

    fn parse_app(&mut self) -> Result<Type, String> {
        let mut ty = self.parse_atom()?;
        loop {
            self.skip_ws();
            if self.consume_word("list") {
                ty = Type::list(ty);
            } else if self.consume_word("pid") {
                ty = Type::pid(ty);
            } else if self.consume_word("BuiltinFiber.await_result") {
                ty = Type::App("BuiltinFiber.await_result".into(), vec![ty]);
            } else if self.consume_word(hiko_builtin_meta::OPTION_ABI.type_name) {
                ty = Type::App(hiko_builtin_meta::OPTION_ABI.type_key.into(), vec![ty]);
            } else {
                break;
            }
        }
        Ok(ty)
    }

    fn parse_atom(&mut self) -> Result<Type, String> {
        self.skip_ws();
        if self.consume("(") {
            let ty = self.parse_arrow()?;
            self.skip_ws();
            if !self.consume(")") {
                return Err("expected ')'".into());
            }
            return Ok(ty);
        }
        if self.consume("'") {
            let name = self.ident()?;
            let var = self
                .vars
                .get(name.as_str())
                .copied()
                .ok_or_else(|| format!("unknown type variable '{name}"))?;
            return Ok(Type::Var(var));
        }
        let ident = self.ident()?;
        if self.opaque.contains(&ident) {
            return Ok(Type::Con(ident));
        }
        if hiko_builtin_meta::runtime_type_owner(&ident)
            .is_some_and(|owner| owner.owned_types().contains(&(ident.as_str(), 0)))
        {
            return Ok(Type::Con(ident));
        }
        Type::primitive(&ident).ok_or_else(|| format!("unknown type constructor '{ident}"))
    }

    fn ident(&mut self) -> Result<String, String> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.chars.len()
            && (self.chars[self.pos].is_ascii_alphanumeric()
                || self.chars[self.pos] == '_'
                || self.chars[self.pos] == '.')
        {
            self.pos += 1;
        }
        if self.pos == start {
            Err(format!("expected identifier at byte {}", self.pos))
        } else {
            Ok(self.chars[start..self.pos].iter().collect())
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn consume(&mut self, expected: &str) -> bool {
        self.skip_ws();
        let expected_chars: Vec<char> = expected.chars().collect();
        if self.chars[self.pos..].starts_with(&expected_chars) {
            self.pos += expected_chars.len();
            true
        } else {
            false
        }
    }

    fn consume_word(&mut self, expected: &str) -> bool {
        self.skip_ws();
        let start = self.pos;
        if !self.consume(expected) {
            return false;
        }
        if self.pos < self.chars.len()
            && (self.chars[self.pos].is_ascii_alphanumeric() || self.chars[self.pos] == '_')
        {
            self.pos = start;
            false
        } else {
            true
        }
    }
}

impl Default for InferCtx {
    fn default() -> Self {
        Self::new()
    }
}

impl InferCtx {
    pub fn new() -> Self {
        Self {
            subst: HashMap::new(),
            next_var: 0,
            source_labels: HashMap::from([(0, "entry module".to_string())]),
            extension_type_names: HashMap::new(),
            names: SourceNames::default(),
            levels: Vec::new(),
            level: TOP_LEVEL,
            datatype_constructors: HashMap::new(),
            warnings: Vec::new(),
            codegen: CodegenFacts::default(),
            pending: Vec::new(),
            decl_depth: 0,
            interner: StringInterner::new(),
            work: Cell::new(0),
            max_work: DEFAULT_MAX_TYPE_WORK,
            work_exhausted: Cell::new(false),
            work_context: Cell::new(None),
            first_work_failure: Cell::new(None),
        }
    }

    pub fn set_source_label(&mut self, source_id: u64, label: String) {
        self.source_labels.insert(source_id, label);
    }

    /// Switch only source-visible lookup state. The caller separately suspends
    /// the current declaration and activates source-local expression types.
    /// This is not rollback: failed compilations still consume the same budget.
    pub fn swap_source_names(&mut self, names: &mut SourceNames) {
        std::mem::swap(&mut self.names, names);
    }

    /// Declare an opaque type named `name`, for values an extension creates
    /// and consumes, such as a client handle. It resolves like a primitive in
    /// source annotations and extension signatures.
    pub fn add_opaque_type(&mut self, name: &str) -> Result<(), String> {
        let mut source = String::new();
        for part in name.split('_') {
            let mut chars = part.chars();
            if let Some(first) = chars.next() {
                source.push(first.to_ascii_uppercase());
                source.push_str(chars.as_str());
            }
        }
        if !source.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(format!(
                "extension type '{name}' has no uppercase source name"
            ));
        }
        if Type::is_source_primitive(&source) || self.names.type_arities.contains_key(&source) {
            return Err(format!(
                "extension type '{name}' maps to '{source}', which is already a type name in this source"
            ));
        }
        // Public types can carry this identity into callers without carrying
        // the extension's private source binding along.
        self.extension_type_names
            .entry(name.to_owned())
            .or_insert_with(|| source.clone());
        self.names.type_arities.insert(source.clone(), 0);
        self.names.type_identities.insert(source, name.to_owned());
        self.names.opaque_types.push(name.to_string());
        Ok(())
    }

    /// Bind an extension builtin's type. Call `add_opaque_type` first for
    /// any opaque type the signature names.
    pub fn bind_extension_builtin(
        &mut self,
        name: &str,
        sig: hiko_builtin_meta::BuiltinTypeSignature,
    ) -> Result<(), String> {
        if self.lookup(name).is_some() || hiko_builtin_meta::builtin_meta(name).is_some() {
            return Err(format!("extension builtin '{name}' is already defined"));
        }
        let scheme = self
            .parse_builtin_scheme(sig)
            .map_err(|err| format!("invalid type for extension builtin '{name}': {err}"))?;
        self.bind(name.to_string(), scheme);
        self.names.basis_values.insert(name.to_string());
        Ok(())
    }

    fn parse_builtin_scheme(
        &mut self,
        sig: hiko_builtin_meta::BuiltinTypeSignature,
    ) -> Result<Scheme, String> {
        let mut vars = HashMap::new();
        let mut scheme_vars = Vec::new();
        for name in sig.vars {
            let var = self.fresh_id();
            vars.insert(*name, var);
            scheme_vars.push(var);
        }
        let row = self.fresh_id();
        scheme_vars.push(row);
        let mut parser = BuiltinTypeParser::new(sig.ty, vars, row, &self.names.opaque_types);
        let ty = parser.parse()?;
        Ok(Scheme {
            vars: scheme_vars,
            ty,
        })
    }

    // ── Fresh variables ──────────────────────────────────────────────

    fn fresh_id(&mut self) -> u32 {
        let v = self.next_var;
        self.next_var += 1;
        self.levels.push(self.level);
        v
    }

    /// Run `f` one level deeper: inference of a let-bound right-hand side,
    /// so that `generalize` afterwards takes the variables it created and
    /// did not share with the environment. The level is restored whatever
    /// `f` returns.
    fn at_inner_level<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.level += 1;
        let result = f(self);
        self.level -= 1;
        result
    }

    /// Bind the unbound variable `v` to `ty`, whose variables are unbound
    /// too. They now occur wherever `v` does, so none may stay above `v`'s
    /// level.
    fn bind_var(&mut self, v: u32, ty: Type) {
        self.lower_levels(&ty, self.levels[v as usize]);
        self.subst.insert(v, ty);
    }

    /// Unify two distinct unbound variables. The newer one (higher level,
    /// then higher id) is bound to the older, so the older stays the
    /// representative: binding the other way round would let
    /// `val u0 = y  val u1 = y ...` grow `y`'s type into a chain
    /// `'a -> 'u0 -> 'u1 -> ...` that every later `apply` walks.
    fn link_vars(&mut self, a: u32, b: u32) {
        let key = |v: u32| (self.levels[v as usize], v);
        let (newer, older) = if key(a) > key(b) { (a, b) } else { (b, a) };
        self.bind_var(newer, Type::Var(older));
    }

    /// Lower the level of every variable of `ty` (unbound variables only) to
    /// at most `level`.
    fn lower_levels(&mut self, ty: &Type, level: u32) {
        match ty {
            Type::Var(u) => {
                let l = &mut self.levels[*u as usize];
                *l = (*l).min(level);
            }
            Type::Arrow(a, b, row) => {
                self.lower_levels(a, level);
                self.lower_levels(b, level);
                self.lower_levels(row, level);
            }
            Type::Row(_, tail) => {
                if let Some(tail) = tail {
                    self.lower_levels(tail, level);
                }
            }
            Type::Record(fields) => fields.iter().for_each(|(_, t)| self.lower_levels(t, level)),
            Type::Tuple(ts) | Type::App(_, ts) => {
                for t in ts {
                    self.lower_levels(t, level);
                }
            }
            Type::Con(_) => {}
        }
    }

    fn fresh(&mut self) -> Type {
        Type::Var(self.fresh_id())
    }

    /// A fresh open row `{| e}`.
    fn fresh_row(&mut self) -> Type {
        Type::open_row(self.fresh_id())
    }

    /// `from -> to` with a fresh open row.
    fn arrow(&mut self, from: Type, to: Type) -> Type {
        let row = self.fresh_row();
        Type::arrow(from, to, row)
    }

    /// The row variable that every unmarked arrow in one annotation shares.
    fn annotation_row(&mut self, ann: &mut Annotation) -> u32 {
        match ann.row {
            Some(v) => v,
            None => {
                let v = self.fresh_id();
                ann.row = Some(v);
                v
            }
        }
    }

    // ── Work limit ───────────────────────────────────────────────────

    pub fn set_max_type_work(&mut self, max_work: u64) {
        self.max_work = max_work;
    }

    pub fn type_work(&self) -> u64 {
        self.work.get()
    }

    fn work_exhausted(&self) -> bool {
        self.work_exhausted.get()
    }

    /// Reserve before visiting/copying. Refusal is sticky even at u64::MAX.
    fn charge_amount(&self, amount: u64) -> bool {
        if self.work_exhausted() {
            return false;
        }
        if let Some(used) = self.work.get().checked_add(amount)
            && used <= self.max_work
        {
            self.work.set(used);
            return true;
        }
        self.work_exhausted.set(true);
        self.first_work_failure.set(self.work_context.get());
        false
    }

    /// Legacy walkers use placeholders; infer_decl still always rejects them.
    fn charge(&self) -> bool {
        self.charge_amount(1)
    }

    fn budget_error(&self, fallback: Span) -> TypeError {
        let context = self.first_work_failure.get().unwrap_or(WorkContext {
            construct: WorkConstruct::Inference,
            span: fallback,
        });
        let construct = match context.construct {
            WorkConstruct::Inference => "type inference",
            WorkConstruct::Pattern => "pattern matching",
            WorkConstruct::Alias => "type alias expansion",
        };
        self.err(
            &format!(
                "type checking exceeded its work limit: max_type_work ({}); \
             the types in this declaration are too large ({construct})",
                self.max_work
            ),
            context.span,
        )
    }

    fn charge_at(&self, context: WorkContext, amount: usize) -> Result<(), TypeError> {
        let previous = self.work_context.replace(Some(context));
        let paid = self.charge_amount(u64::try_from(amount).unwrap_or(u64::MAX));
        self.work_context.set(previous);
        if paid {
            Ok(())
        } else {
            Err(self.budget_error(context.span))
        }
    }

    fn map_record(
        fields: &[(String, Type)],
        mut map: impl FnMut(&str, &Type) -> Result<Type, TypeError>,
    ) -> Result<Type, TypeError> {
        Ok(Type::Record(
            fields
                .iter()
                .map(|(label, ty)| {
                    let ty = map(label, ty)?;
                    Ok((label.clone(), ty))
                })
                .collect::<Result<_, _>>()?,
        ))
    }

    fn infer_record<T>(
        &mut self,
        fields: &[RecordField<T>],
        span: Span,
        mut infer: impl FnMut(&mut Self, &T) -> Result<Type, TypeError>,
    ) -> Result<Type, TypeError> {
        let context = self.work_context.get().unwrap_or(WorkContext {
            construct: WorkConstruct::Inference,
            span,
        });
        self.charge_at(context, fields.len())?;
        self.charge_at(context, record_sort_work(fields, &self.interner))?;
        let mut types = Vec::with_capacity(fields.len());
        for field in fields {
            types.push(Some(infer(self, &field.value)?));
        }
        let shape = record_order(fields, &self.interner)
            .into_iter()
            .map(|i| {
                let label = self.interner.resolve(fields[i].label).to_owned();
                (label, types[i].take().expect("each field once"))
            })
            .collect();
        Ok(Type::Record(shape))
    }

    /// Checked deep copying, including dynamic buffers, before allocation.
    fn copy_type(&self, ty: &Type, context: WorkContext) -> Result<Type, TypeError> {
        self.charge_at(context, 1)?;
        let copy = |ty| self.copy_type(ty, context);
        Ok(match ty {
            Type::Var(v) => Type::Var(*v),
            Type::Con(name) => {
                self.charge_at(context, name.len())?;
                Type::Con(name.clone())
            }
            Type::App(name, args) => {
                self.charge_at(context, name.len())?;
                Type::App(
                    name.clone(),
                    args.iter().map(copy).collect::<Result<_, _>>()?,
                )
            }
            Type::Arrow(a, b, row) => Type::arrow(copy(a)?, copy(b)?, copy(row)?),
            Type::Tuple(items) => Type::Tuple(items.iter().map(copy).collect::<Result<_, _>>()?),
            Type::Record(fields) => Self::map_record(fields, |label, ty| {
                self.charge_at(context, 1 + label.len())?;
                self.copy_type(ty, context)
            })?,
            Type::Row(labels, tail) => {
                let labels = labels
                    .iter()
                    .map(|label| {
                        self.charge_at(context, 1 + label.len())?;
                        Ok(label.clone())
                    })
                    .collect::<Result<_, TypeError>>()?;
                Type::Row(labels, tail.as_deref().map(copy).transpose()?.map(Box::new))
            }
        })
    }

    fn alias_definition(&self, name: &str, span: Span) -> Option<(Vec<u32>, Option<u32>, Type)> {
        let (params, row, body) = self.names.type_aliases.get(name)?;
        let context = WorkContext {
            construct: WorkConstruct::Alias,
            span,
        };
        self.charge_at(context, params.len()).ok()?;
        let body = self.copy_type(body, context).ok()?;
        Some((params.clone(), *row, body))
    }

    // ── Substitution ─────────────────────────────────────────────────

    fn apply(&self, ty: &Type) -> Type {
        self.apply_with(ty, true)
    }

    /// `apply`, charging the work counter only if `charge`: the test-only
    /// checks must not change what a program may cost.
    fn apply_with(&self, ty: &Type, charge: bool) -> Type {
        if charge && !self.charge() {
            return Type::unit();
        }
        let apply = |t| self.apply_with(t, charge);
        match ty {
            Type::Var(v) => match self.subst.get(v) {
                Some(t) => apply(t),
                None => ty.clone(),
            },
            Type::Arrow(a, b, row) => Type::arrow(apply(a), apply(b), apply(row)),
            Type::Row(labels, tail) => match tail {
                None => ty.clone(),
                Some(tail) => extend_row(labels, apply(tail)),
            },
            Type::Tuple(ts) => Type::Tuple(ts.iter().map(apply).collect()),
            Type::Record(fields) => {
                let mut result = Vec::with_capacity(fields.len());
                for (label, ty) in fields {
                    if charge && !self.charge_amount(1 + label.len() as u64) {
                        return Type::unit();
                    }
                    result.push((label.clone(), apply(ty)));
                }
                Type::Record(result)
            }
            Type::App(n, args) => Type::App(n.clone(), args.iter().map(apply).collect()),
            Type::Con(_) => ty.clone(),
        }
    }

    /// Replace type variables according to `mapping`, leaving others untouched.
    fn substitute_vars(&self, ty: &Type, mapping: &HashMap<u32, Type>) -> Type {
        self.substitute_vars_checked(ty, mapping)
            .unwrap_or_else(|_| Type::unit())
    }

    fn substitute_vars_checked(
        &self,
        ty: &Type,
        mapping: &HashMap<u32, Type>,
    ) -> Result<Type, TypeError> {
        let context = self.work_context.get().unwrap_or(WorkContext {
            construct: WorkConstruct::Inference,
            span: Span::dummy(),
        });
        self.charge_at(context, 1)?;
        let substitute = |ty| self.substitute_vars_checked(ty, mapping);
        Ok(match ty {
            Type::Var(v) => self.copy_type(mapping.get(v).unwrap_or(ty), context)?,
            Type::Arrow(a, b, row) => Type::arrow(substitute(a)?, substitute(b)?, substitute(row)?),
            Type::Row(labels, Some(tail)) => {
                let tail = substitute(tail)?;
                // extend_row copies labels from BOTH rows, not just the row node.
                for label in labels.iter().chain(match &tail {
                    Type::Row(more, _) => more.iter(),
                    _ => [].iter(),
                }) {
                    self.charge_at(context, 1 + label.len())?;
                }
                extend_row(labels, tail)
            }
            Type::Row(_, None) | Type::Con(_) => self.copy_type(ty, context)?,
            Type::Tuple(ts) => Type::Tuple(ts.iter().map(substitute).collect::<Result<_, _>>()?),
            Type::Record(fields) => Self::map_record(fields, |label, ty| {
                self.charge_at(context, 1 + label.len())?;
                self.substitute_vars_checked(ty, mapping)
            })?,
            Type::App(name, args) => {
                self.charge_at(context, name.len())?;
                Type::App(
                    name.clone(),
                    args.iter().map(substitute).collect::<Result<_, _>>()?,
                )
            }
        })
    }

    fn apply_scheme(&self, scheme: &Scheme) -> Scheme {
        Scheme {
            vars: scheme.vars.clone(),
            ty: self.apply(&scheme.ty),
        }
    }

    // ── Unification ──────────────────────────────────────────────────

    fn unify_records(
        &mut self,
        left: &[(String, Type)],
        right: &[(String, Type)],
        span: Span,
        mut mismatch: Option<&mut Vec<RecordMismatch>>,
    ) -> Result<(), TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span,
        };
        let mut unmatched = None;
        for (i, (name, _)) in left.iter().enumerate() {
            let Some((candidate, _)) = right.get(i) else {
                unmatched = Some(name);
                break;
            };
            self.charge_at(context, 1 + name.len().min(candidate.len()))?;
            if name != candidate {
                unmatched = Some(name.min(candidate));
                break;
            }
        }
        if let Some(name) = unmatched.or_else(|| right.get(left.len()).map(|(name, _)| name)) {
            if let Some(path) = mismatch {
                path.push(RecordMismatch::Label(name.clone()));
            }
            return Err(self.err(
                &format!("record shape mismatch: unmatched field '{name}'"),
                span,
            ));
        }
        for ((label, a), (_, b)) in left.iter().zip(right) {
            self.unify_at(a, b, span, mismatch.as_deref_mut())
                .map_err(|error| {
                    // A work-limit refusal is not about this field.
                    if self.work_exhausted() {
                        return error;
                    }
                    if let Some(path) = mismatch.as_deref_mut() {
                        path.push(RecordMismatch::Value(label.clone()));
                    }
                    self.err(
                        &format!("record field '{label}': {}", error.message),
                        error.span,
                    )
                })?;
        }
        Ok(())
    }

    fn unify_record_sites(
        &mut self,
        left: &Type,
        right: &Type,
        span: Span,
        mut actual: Option<RecordSite<'_>>,
        mut expected: Option<RecordSite<'_>>,
    ) -> Result<(), TypeError> {
        let mut path = Vec::new();
        self.unify_at(left, right, span, Some(&mut path))
            .map_err(|mut err| {
                if path.is_empty() || self.work_exhausted() {
                    return err;
                }
                err.span = actual.or(expected).map_or(span, RecordSite::span);
                for mismatch in path.iter().rev() {
                    let (RecordMismatch::Label(name) | RecordMismatch::Value(name)) = mismatch;
                    let a = actual.and_then(|site| site.field(name, &self.interner));
                    let b = expected.and_then(|site| site.field(name, &self.interner));
                    let Some((label, value)) = a.or(b) else { break };
                    err.span = match mismatch {
                        RecordMismatch::Label(_) => label,
                        RecordMismatch::Value(_) => value.span(),
                    };
                    actual = a.map(|(_, site)| site);
                    expected = b.map(|(_, site)| site);
                }
                err
            })
    }

    fn unify(&mut self, t1: &Type, t2: &Type, span: Span) -> Result<(), TypeError> {
        self.unify_at(t1, t2, span, None)
    }

    fn unify_at(
        &mut self,
        t1: &Type,
        t2: &Type,
        span: Span,
        mismatch: Option<&mut Vec<RecordMismatch>>,
    ) -> Result<(), TypeError> {
        let t1 = self.apply(t1);
        let t2 = self.apply(t2);
        match (&t1, &t2) {
            (Type::Var(a), Type::Var(b)) if a == b => Ok(()),
            (Type::Var(a), Type::Var(b)) => {
                self.link_vars(*a, *b);
                Ok(())
            }
            (Type::Var(v), _) => {
                if self.occurs(*v, &t2) {
                    return Err(self.err("infinite type (occurs check failed)", span));
                }
                self.bind_var(*v, t2);
                Ok(())
            }
            (_, Type::Var(v)) => {
                if self.occurs(*v, &t1) {
                    return Err(self.err("infinite type (occurs check failed)", span));
                }
                self.bind_var(*v, t1);
                Ok(())
            }
            (Type::Con(a), Type::Con(b)) if a == b => Ok(()),
            (Type::Arrow(a1, b1, r1), Type::Arrow(a2, b2, r2)) => {
                self.unify(a1, a2, span)?;
                self.unify(b1, b2, span)?;
                self.unify(r1, r2, span)
            }
            (Type::Row(l1, t1), Type::Row(l2, t2)) => self.unify_rows(l1, t1, l2, t2, span),
            (Type::Record(left), Type::Record(right)) => {
                self.unify_records(left, right, span, mismatch)
            }
            (Type::Tuple(ts1), Type::Tuple(ts2)) if ts1.len() == ts2.len() => {
                for (a, b) in ts1.iter().zip(ts2.iter()) {
                    self.unify(a, b, span)?;
                }
                Ok(())
            }
            (Type::App(n1, args1), Type::App(n2, args2))
                if n1 == n2 && args1.len() == args2.len() =>
            {
                for (a, b) in args1.iter().zip(args2.iter()) {
                    self.unify(a, b, span).map_err(|err| {
                        if n1 == "pid" {
                            self.err(
                                &format!(
                                    "{} (matching {} with {})",
                                    err.message,
                                    self.display(&t1),
                                    self.display(&t2)
                                ),
                                err.span,
                            )
                        } else {
                            err
                        }
                    })?;
                }
                Ok(())
            }
            _ => {
                let (expected, found) =
                    Type::display_mismatch(t1, t2, &self.extension_type_names, |name| {
                        if let Some((id, _)) =
                            name.strip_prefix("$source").and_then(|n| n.split_once(':'))
                        {
                            id.parse::<u64>()
                                .ok()
                                .and_then(|id| self.source_labels.get(&id))
                                .cloned()
                                .unwrap_or_else(|| format!("source {id}"))
                        } else if name == hiko_builtin_meta::OPTION_ABI.type_key {
                            hiko_builtin_meta::OPTION_ABI.module.to_string()
                        } else {
                            "initial basis".to_string()
                        }
                    });
                Err(self.err(
                    &format!("type mismatch: expected {expected}, found {found}"),
                    span,
                ))
            }
        }
    }

    /// Unify the rows `{l1 | t1}` and `{l2 | t2}` (labels sorted and
    /// distinct, tails resolved). Each side's tail takes the labels only the
    /// other side has; when both are open they share a fresh tail. A closed
    /// side cannot take labels.
    fn unify_rows(
        &mut self,
        l1: &[String],
        t1: &Option<Box<Type>>,
        l2: &[String],
        t2: &Option<Box<Type>>,
        span: Span,
    ) -> Result<(), TypeError> {
        let only1: Vec<String> = l1.iter().filter(|l| !l2.contains(l)).cloned().collect();
        let only2: Vec<String> = l2.iter().filter(|l| !l1.contains(l)).cloned().collect();
        let mismatch = |this: &Self| {
            this.err(
                &format!(
                    "effect mismatch: {} and {}",
                    Type::Row(l1.to_vec(), t1.clone()),
                    Type::Row(l2.to_vec(), t2.clone())
                ),
                span,
            )
        };
        let tail_var = |tail: &Option<Box<Type>>| match tail.as_deref() {
            None => None,
            Some(Type::Var(v)) => Some(*v),
            Some(_) => unreachable!("an applied row's tail is a variable or absent"),
        };
        match (tail_var(t1), tail_var(t2)) {
            // The same tail, or both closed: the labels must agree.
            (a, b) if a == b => {
                if only1.is_empty() && only2.is_empty() {
                    Ok(())
                } else {
                    Err(mismatch(self))
                }
            }
            (Some(a), Some(b)) => {
                if only1.is_empty() && only2.is_empty() {
                    // Same labels: the tails stand for the same effects.
                    self.link_vars(a, b);
                } else {
                    let tail = self.fresh();
                    self.bind_var(a, Type::row(only2, Some(tail.clone())));
                    self.bind_var(b, Type::row(only1, Some(tail)));
                }
                Ok(())
            }
            // One side is closed: the open side may not have labels the
            // closed side lacks, and its tail takes the closed side's extra
            // labels.
            (open_tail, _) => {
                let (open, open_only, closed_only) = match open_tail {
                    Some(a) => (a, &only1, only2),
                    None => (tail_var(t2).expect("one side is open"), &only2, only1),
                };
                if !open_only.is_empty() {
                    return Err(mismatch(self));
                }
                self.bind_var(open, Type::row(closed_only, None));
                Ok(())
            }
        }
    }

    fn occurs(&self, v: u32, ty: &Type) -> bool {
        if !self.charge() {
            return false;
        }
        match ty {
            Type::Var(u) => {
                if let Some(t) = self.subst.get(u) {
                    self.occurs(v, t)
                } else {
                    v == *u
                }
            }
            Type::Arrow(a, b, row) => self.occurs(v, a) || self.occurs(v, b) || self.occurs(v, row),
            Type::Row(_, tail) => tail.as_ref().is_some_and(|tail| self.occurs(v, tail)),
            Type::Tuple(ts) | Type::App(_, ts) => ts.iter().any(|t| self.occurs(v, t)),
            Type::Record(fields) => fields.iter().any(|(_, t)| self.occurs(v, t)),
            Type::Con(_) => false,
        }
    }

    // ── Generalization and instantiation ─────────────────────────────

    /// Generalize `ty` over its variables above the current level: those
    /// created in the right-hand side just inferred and not shared with the
    /// environment.
    fn generalize(&self, ty: &Type) -> Scheme {
        let ty = self.apply(ty);
        let vars: Vec<u32> = ty
            .free_vars()
            .into_iter()
            .filter(|&v| self.levels[v as usize] > self.level)
            .collect();
        #[cfg(any(test, feature = "check-generalization"))]
        self.check_levels_agree(&ty, &vars);
        Scheme { vars, ty }
    }

    /// The scheme of a binding that is not generalized (the value
    /// restriction): its type now belongs to the environment at this level.
    fn monomorphize(&mut self, ty: &Type) -> Scheme {
        let ty = self.apply(ty);
        self.lower_levels(&ty, self.level);
        Scheme::mono(ty)
    }

    fn instantiate(&mut self, scheme: &Scheme) -> Type {
        self.instantiate_applied(self.apply(&scheme.ty), &scheme.vars)
    }

    fn instantiate_applied(&mut self, ty: Type, vars: &[u32]) -> Type {
        let mapping: HashMap<u32, Type> = vars.iter().map(|&v| (v, self.fresh())).collect();
        self.substitute_vars(&ty, &mapping)
    }

    // ── Environment ──────────────────────────────────────────────────

    fn lookup(&self, name: &str) -> Option<&Scheme> {
        for scope in self.names.scopes.iter().rev() {
            if let Some(s) = scope.get(name) {
                return Some(s);
            }
        }
        None
    }

    fn bind(&mut self, name: String, scheme: Scheme) {
        if self.names.scopes.len() == 1 {
            self.names.value_origins.remove(&name);
            self.names.basis_values.remove(&name);
        }
        self.names.scopes.last_mut().unwrap().insert(name, scheme);
    }

    fn push_scope(&mut self) {
        self.names.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.names.scopes.pop();
    }

    /// Begin the private declarations of `local`, including loader-driven inference.
    pub fn begin_local_scope(&mut self) {
        self.push_scope();
    }

    /// Begin the public declarations while retaining access to private bindings.
    pub fn begin_local_exports(&mut self) {
        self.push_scope();
    }

    /// Close both scopes and publish only a successfully inferred public body.
    pub fn end_local_scope(&mut self, success: bool) {
        let exported = self.names.scopes.pop().unwrap();
        self.pop_scope();
        if success {
            for (name, scheme) in exported {
                self.bind(name, scheme);
            }
        }
    }

    // ── Program inference ────────────────────────────────────────────

    pub fn infer_program(&mut self, program: &Program) -> Result<(), TypeError> {
        for decl in &program.decls {
            self.infer_decl(decl)?;
        }
        Ok(())
    }

    /// Elaborate an embedded builtin module's runtime-owned types and private builtins.
    /// The caller must establish source identity; never call this for user,
    /// file-backed or extension declarations, even if their names match.
    pub fn infer_builtin_module(
        &mut self,
        module: &hiko_builtin_meta::InternalBuiltinModule,
        decls: &[Decl],
    ) -> Result<(), TypeError> {
        let old_owner = self.names.runtime_module.replace(*module);
        for &(key, _) in module.owned_types() {
            if !self.datatype_constructors.contains_key(key) {
                self.names
                    .type_arities
                    .remove(hiko_builtin_meta::runtime_source_type_name(key));
            }
        }
        let mut previous = Vec::new();
        for meta in hiko_builtin_meta::builtins() {
            if !meta.surface.is_owned_by(module.import_name) {
                continue;
            }
            let sig = hiko_builtin_meta::builtin_type_signature(meta.name)
                .expect("module-only builtins have signatures");
            let scheme = self
                .parse_builtin_scheme(sig)
                .expect("valid internal builtin signature");
            let old = self
                .names
                .scopes
                .last_mut()
                .unwrap()
                .insert(meta.name.into(), scheme);
            previous.push((meta.name, old));
        }
        // Ordinary inference handles the desugared structure's Local block,
        // checks payloads/constructors and records the runtime ABI tags.
        let result = decls.iter().try_for_each(|decl| self.infer_decl(decl));
        // Restore reservations even when elaboration failed partway through.
        self.names.runtime_module = old_owner;
        for &(key, arity) in module.owned_types() {
            self.names
                .type_arities
                .entry(hiko_builtin_meta::runtime_source_type_name(key).into())
                .or_insert(arity);
        }
        for (name, old) in previous {
            let scope = self.names.scopes.last_mut().unwrap();
            if let Some(scheme) = old {
                scope.insert(name.into(), scheme);
            } else {
                scope.remove(name);
            }
        }
        result
    }

    // ── Declaration inference ────────────────────────────────────────

    /// Infer the declarations up to the matching [`Self::end_declaration`]
    /// as one top-level declaration: an overloaded operator in any of them
    /// may be decided by any later one. The compiler uses this for a
    /// `local` block, whose parts it infers one by one.
    pub fn begin_declaration(&mut self) {
        self.decl_depth += 1;
    }

    /// End what [`Self::begin_declaration`] began; `completed` says whether
    /// its inference succeeded. At the end of a top-level declaration that
    /// completed, every overloaded operator must have been decided.
    pub fn end_declaration(&mut self, completed: bool) -> Result<(), TypeError> {
        self.decl_depth = self
            .decl_depth
            .checked_sub(1)
            .expect("end_declaration without begin_declaration");
        if self.decl_depth > 0 {
            return Ok(());
        }
        let result = if completed {
            self.finish_overloads()
        } else {
            Ok(())
        };
        self.pending.clear();
        result
    }

    /// Set aside the declaration in progress, to infer an imported module
    /// (a `use` inside `local`) as top-level declarations of its own: the
    /// importer's code must not decide the module's operators, or the
    /// module's types would depend on where it is first imported.
    pub fn suspend_declaration(&mut self) -> SuspendedDeclaration {
        SuspendedDeclaration {
            depth: std::mem::take(&mut self.decl_depth),
            pending: std::mem::take(&mut self.pending),
        }
    }

    /// Return to the declaration [`Self::suspend_declaration`] set aside.
    pub fn resume_declaration(&mut self, suspended: SuspendedDeclaration) {
        debug_assert!(self.decl_depth == 0 && self.pending.is_empty());
        self.decl_depth = suspended.depth;
        self.pending = suspended.pending;
    }

    pub fn infer_decl(&mut self, decl: &Decl) -> Result<(), TypeError> {
        if self.work_exhausted() {
            return Err(self.budget_error(decl.span));
        }
        let scopes = self.names.scopes.len();
        let previous = self.work_context.replace(Some(WorkContext {
            construct: WorkConstruct::Inference,
            span: decl.span,
        }));
        self.begin_declaration();
        let result = self.infer_decl_inner(decl);
        if result.is_err() {
            // An error leaves inference mid-way. Drop the scopes it left
            // open: their monomorphic bindings hold variables above this
            // level, which a later declaration must not see.
            self.names.scopes.truncate(scopes);
        }
        let ended = self.end_declaration(result.is_ok());
        let result = result.and(ended);
        self.work_context.set(previous);
        if self.work_exhausted() {
            return Err(self.budget_error(decl.span));
        }
        result
    }

    fn infer_decl_inner(&mut self, decl: &Decl) -> Result<(), TypeError> {
        match &decl.kind {
            DeclKind::Val(pat, expr) => {
                if let (PatKind::Constructor(alias, None), ExprKind::Constructor(target)) =
                    (&pat.kind, &expr.kind)
                {
                    let alias = self.interner.resolve(*alias).to_string();
                    let target = self.interner.resolve(*target).to_string();
                    return self
                        .bind_constructor_alias(&alias, &target)
                        .map_err(|message| self.err(&message, decl.span));
                }
                let bindings = self.at_inner_level(|this| {
                    let expr_ty = this.infer_expr(expr)?;
                    let (pat_ty, bindings) = this.infer_pat(pat)?;
                    this.unify_record_sites(
                        &expr_ty,
                        &pat_ty,
                        decl.span,
                        Some(RecordSite::Expr(expr)),
                        Some(RecordSite::Pat(pat)),
                    )?;
                    Ok::<_, TypeError>(bindings)
                })?;
                let can_gen = is_syntactic_value(expr);
                for (name, ty) in bindings {
                    if self.names.constructors.contains_key(&name) {
                        return Err(self.err(
                            &format!("cannot shadow constructor '{name}' with a value binding"),
                            decl.span,
                        ));
                    }
                    let scheme = if can_gen {
                        self.generalize(&ty)
                    } else {
                        self.monomorphize(&ty)
                    };
                    self.bind(name, scheme);
                }
                Ok(())
            }
            DeclKind::ValRec(sym, expr) => {
                // A scope for the monomorphic self-binding, gone before
                // generalizing.
                let name = self.interner.resolve(*sym).to_string();
                self.push_scope();
                let func_var = self.at_inner_level(|this| {
                    let func_var = this.fresh();
                    this.bind(name.clone(), Scheme::mono(func_var.clone()));
                    let expr_ty = this.infer_expr(expr)?;
                    this.unify(&func_var, &expr_ty, decl.span)?;
                    Ok::<_, TypeError>(func_var)
                })?;
                self.pop_scope();
                let scheme = self.generalize(&func_var);
                self.bind(name, scheme);
                Ok(())
            }
            DeclKind::Fun(bindings) => self.infer_fun_bindings(bindings),
            DeclKind::Datatype(dt) => self.register_datatype(dt),
            DeclKind::TypeAlias(ta) => self.register_type_alias(ta),
            DeclKind::AbstractType(dt) => self.register_abstract_type(dt),
            DeclKind::ExportVal {
                public_name,
                internal_name,
                ty,
            } => {
                let internal = self.interner.resolve(*internal_name).to_string();
                let Some(internal_scheme) = self.lookup(&internal).cloned() else {
                    return Err(self.err(&unbound_message(&internal), decl.span));
                };

                let mut ann = Annotation::default();
                let export_ty = self.resolve_type_expr(ty, &mut ann)?;
                let public = self.interner.resolve(*public_name).to_string();
                if self.names.constructors.contains_key(&public) {
                    return Err(self.err(
                        &format!("cannot shadow constructor '{public}' with a value binding"),
                        decl.span,
                    ));
                }
                self.check_matches_signature(
                    &public,
                    &internal_scheme,
                    &export_ty,
                    &mut ann,
                    decl.span,
                )?;
                let scheme = Scheme {
                    vars: export_ty.free_vars(),
                    ty: export_ty,
                };
                self.bind(public, scheme);
                Ok(())
            }
            DeclKind::Local(locals, body) => {
                self.begin_local_scope();
                let result = locals.iter().try_for_each(|d| self.infer_decl(d));
                self.begin_local_exports();
                let result = result.and_then(|()| body.iter().try_for_each(|d| self.infer_decl(d)));
                self.end_local_scope(result.is_ok());
                result
            }
            DeclKind::Import(_) | DeclKind::ImportWithNames(_, _) => Ok(()),
            DeclKind::Signature(_) => unreachable!("signatures must be removed before inference"),
            DeclKind::Structure { .. } => {
                unreachable!("structures must be flattened before inference")
            }
            DeclKind::Effect(sym, payload) => {
                let name = self.interner.resolve(*sym).to_string();
                // Payload types are closed: a type variable here would be
                // generalized at each `perform` site while handlers see a
                // single unknown type.
                let arg_type = if let Some(ty_expr) = payload {
                    self.resolve_type_expr_strict(ty_expr, &mut Annotation::default())?
                } else {
                    Type::unit()
                };
                // The payload has no type variables, but a function type in
                // it has a row variable, which every `perform` and handler
                // shares like the result type.
                self.lower_levels(&arg_type, NEVER_GENERALIZED);
                let result_id = self.fresh_id();
                self.levels[result_id as usize] = NEVER_GENERALIZED;
                let context = WorkContext {
                    construct: WorkConstruct::Inference,
                    span: decl.span,
                };
                let declared_arg = self.copy_type(&arg_type, context)?;
                self.names
                    .effect_declarations
                    .insert(decl.span, (declared_arg, Type::Var(result_id)));
                self.names.effect_origins.remove(&name);
                self.names
                    .effect_sigs
                    .insert(name, (arg_type, Type::Var(result_id)));
                Ok(())
            }
        }
    }

    fn infer_fun_bindings(&mut self, bindings: &[FunBinding]) -> Result<(), TypeError> {
        self.push_scope();
        let func_vars = self.at_inner_level(|this| {
            // Monomorphic bindings for all functions (enables mutual recursion)
            let func_vars: Vec<Type> = bindings
                .iter()
                .map(|b| {
                    let v = this.fresh();
                    let name = this.interner.resolve(b.name).to_string();
                    this.bind(name, Scheme::mono(v.clone()));
                    v
                })
                .collect();
            for (binding, func_var) in bindings.iter().zip(func_vars.iter()) {
                let func_ty = this.infer_fun_binding(binding)?;
                this.unify(func_var, &func_ty, binding.span)?;
            }
            Ok::<_, TypeError>(func_vars)
        })?;
        self.pop_scope();

        let schemes: Vec<(String, Scheme)> = bindings
            .iter()
            .zip(func_vars.iter())
            .map(|(b, v)| {
                let name = self.interner.resolve(b.name).to_string();
                (name, self.generalize(v))
            })
            .collect();

        for (name, scheme) in schemes {
            self.bind(name, scheme);
        }
        Ok(())
    }

    fn infer_fun_binding(&mut self, binding: &FunBinding) -> Result<Type, TypeError> {
        let arity = binding.clauses[0].pats.len();
        let arg_vars: Vec<Type> = (0..arity).map(|_| self.fresh()).collect();
        let result_var = self.fresh();

        for clause in &binding.clauses {
            if clause.pats.len() != arity {
                return Err(self.err("clauses have different arities", clause.span));
            }
            self.push_scope();
            for (pat, arg_var) in clause.pats.iter().zip(arg_vars.iter()) {
                let (pat_ty, bindings) = self.infer_pat(pat)?;
                self.unify(&pat_ty, arg_var, pat.span)?;
                for (name, ty) in bindings {
                    self.bind(name, Scheme::mono(ty));
                }
            }
            let body_ty = self.infer_expr(&clause.body)?;
            self.unify(&body_ty, &result_var, clause.body.span)?;
            self.pop_scope();
        }

        // Prepay row/reference construction before allocating it.
        self.charge_at(
            WorkContext {
                construct: WorkConstruct::Pattern,
                span: binding.span,
            },
            binding.clauses.len(),
        )?;
        // Exhaustiveness and redundancy checking for clausal function
        if arity == 1 {
            let resolved = self.apply(&arg_vars[0]);
            let pats: Vec<&Pat> = binding.clauses.iter().map(|c| &c.pats[0]).collect();
            self.check_exhaustiveness(&pats, &resolved, binding.span)?;
        } else {
            // Multi-arg: check as tuple patterns
            let tuple_ty = Type::Tuple(arg_vars.iter().map(|v| self.apply(v)).collect());
            for clause in &binding.clauses {
                self.charge_at(
                    WorkContext {
                        construct: WorkConstruct::Pattern,
                        span: binding.span,
                    },
                    clause.pats.len() + 1,
                )?;
                for pat in &clause.pats {
                    self.charge_pattern_copy(pat, binding.span)?;
                }
            }
            let tuple_pats: Vec<Pat> = binding
                .clauses
                .iter()
                .map(|c| Pat {
                    kind: PatKind::Tuple(c.pats.clone()),
                    span: c.span,
                })
                .collect();
            self.charge_at(
                WorkContext {
                    construct: WorkConstruct::Pattern,
                    span: binding.span,
                },
                tuple_pats.len(),
            )?;
            let pat_refs: Vec<&Pat> = tuple_pats.iter().collect();
            self.check_exhaustiveness(&pat_refs, &tuple_ty, binding.span)?;
        }

        // Build the curried function type: arg1 -> arg2 -> ... -> result
        let mut ty = result_var;
        for arg in arg_vars.into_iter().rev() {
            ty = self.arrow(arg, ty);
        }
        Ok(ty)
    }

    /// Reject a user type name that is already declared or that names a
    /// primitive. Primitives are `Type::Con` values, so a datatype named
    /// `Int` would otherwise be the same type as `int`. Structure members
    /// arrive mangled (`S.t`, `S.$t`); their own name is checked.
    fn check_new_type_name(&self, name: &str, span: Span) -> Result<(), TypeError> {
        let own = hiko_syntax::desugar::member_name(name);
        if Type::is_source_primitive(own) || matches!(own, "List" | "Pid") {
            return Err(self.err(
                &format!("type name '{own}' is reserved for a primitive type"),
                span,
            ));
        }
        // Type aliases are also recorded in `type_arities`.
        if self.names.type_arities.contains_key(name) {
            if let Some(owner) = self
                .names
                .type_identities
                .get(name)
                .and_then(|key| hiko_builtin_meta::runtime_type_owner(key))
            {
                return Err(self.err(
                    &format!(
                        "cannot redefine runtime-owned type '{name}'; import {} to use it",
                        owner.import_name
                    ),
                    span,
                ));
            }
            return Err(self.err(&format!("duplicate type name: {name}"), span));
        }
        Ok(())
    }

    fn register_datatype(&mut self, dt: &DatatypeDecl) -> Result<(), TypeError> {
        let dt_name = self.interner.resolve(dt.name).to_string();
        self.check_new_type_name(&dt_name, dt.span)?;
        let arity = dt.tyvars.len();
        let identity =
            if self.names.canonical_option && dt_name == hiko_builtin_meta::OPTION_SOURCE_TYPE {
                self.validate_option_layout(dt)?;
                hiko_builtin_meta::OPTION_ABI.type_key.to_string()
            } else if let Some(key) = self
                .names
                .runtime_module
                .into_iter()
                .flat_map(|owner| owner.owned_types())
                .map(|&(key, _)| key)
                .find(|key| hiko_builtin_meta::runtime_source_type_name(key) == dt_name)
            {
                key.to_owned()
            } else {
                self.names.identity(&dt_name)
            };
        self.names
            .type_identities
            .insert(dt_name.clone(), identity.clone());
        self.names.type_arities.insert(dt_name.clone(), arity);

        // Create type variables for the parameters
        let param_vars: Vec<(String, u32)> = dt
            .tyvars
            .iter()
            .map(|tv| (self.interner.resolve(*tv).to_string(), self.fresh_id()))
            .collect();

        // The result type: T 'a 'b ...
        let result_ty = if arity == 0 {
            Type::Con(identity.clone())
        } else {
            Type::App(
                identity.clone(),
                param_vars.iter().map(|(_, v)| Type::Var(*v)).collect(),
            )
        };

        let mut all_vars: Vec<u32> = param_vars.iter().map(|(_, v)| *v).collect();
        // Strict resolution adds no type variables, so one copy serves all
        // constructors. It does add the annotation row of function types in
        // payloads, which is quantified with the parameters: for now each
        // use of a constructor gets its own (effect typing, stage 1).
        let mut ann = Annotation::with_tyvars(param_vars.into_iter().collect());
        let payload_row = self.annotation_row(&mut ann);
        all_vars.push(payload_row);

        for con in &dt.constructors {
            let con_name = self.interner.resolve(con.name).to_string();
            if self.names.constructors.contains_key(&con_name) {
                return Err(self.err(&format!("duplicate constructor name: {con_name}"), con.span));
            }
            let mut vars = all_vars.clone();
            let con_ty = if let Some(ref payload_texpr) = con.payload {
                let payload_ty = self.resolve_type_expr_strict(payload_texpr, &mut ann)?;
                // A constructor performs nothing: its own row is open and
                // quantified, separate from the rows inside the payload.
                let row = self.fresh_id();
                vars.push(row);
                Type::arrow(payload_ty, result_ty.clone(), Type::open_row(row))
            } else {
                result_ty.clone()
            };
            let scheme = Scheme { vars, ty: con_ty };
            self.names
                .constructors
                .insert(con_name.clone(), scheme.clone());
            self.bind(con_name, scheme);
        }
        // Store metadata for exhaustiveness checking
        let con_info: Vec<(String, usize)> = dt
            .constructors
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let c_name = self.interner.resolve(c.name).to_string();
                let canonical = self.names.identity(&c_name);
                self.names.constructor_tags.insert(c_name.clone(), i as u16);
                self.names
                    .constructor_tags
                    .insert(canonical.clone(), i as u16);
                self.names
                    .constructor_aliases
                    .insert(c_name, canonical.clone());
                let arity = if c.payload.is_some() { 1 } else { 0 };
                (canonical, arity)
            })
            .collect();
        self.datatype_constructors.insert(identity, con_info);
        Ok(())
    }

    fn register_type_alias(&mut self, ta: &TypeAliasDecl) -> Result<(), TypeError> {
        let ta_name = self.interner.resolve(ta.name).to_string();
        self.check_new_type_name(&ta_name, ta.span)?;
        let mut ann = Annotation::default();
        let mut param_vars = Vec::new();
        for tv in &ta.tyvars {
            let v = self.fresh_id();
            ann.tyvars.insert(self.interner.resolve(*tv).to_string(), v);
            param_vars.push(v);
        }
        let body = self.resolve_type_expr_strict(&ta.ty, &mut ann)?;
        self.names
            .type_aliases
            .insert(ta_name.clone(), (param_vars, ann.row, body));
        self.names.type_arities.insert(ta_name, ta.tyvars.len());
        Ok(())
    }

    fn register_abstract_type(&mut self, dt: &AbstractTypeDecl) -> Result<(), TypeError> {
        let name = self.interner.resolve(dt.name).to_string();
        self.check_new_type_name(&name, dt.span)?;
        let identity = self.names.identity(&name);
        self.names
            .type_identities
            .insert(name.clone(), identity.clone());

        if let Some(implementation) = dt.implementation {
            let impl_name = self.interner.resolve(implementation).to_string();
            let impl_arity = self
                .names
                .type_arities
                .get(&impl_name)
                .copied()
                .ok_or_else(|| self.err(&format!("unknown type: {impl_name}"), dt.span))?;
            if impl_arity != dt.tyvars.len() {
                return Err(self.err(
                    &format!(
                        "type {impl_name} expects {impl_arity} argument(s), got {}",
                        dt.tyvars.len()
                    ),
                    dt.span,
                ));
            }
            self.names.abstract_impls.insert(identity, impl_name);
        }

        self.names.type_arities.insert(name, dt.tyvars.len());
        Ok(())
    }

    /// Check that a structure value matches its signature type.
    ///
    /// The signature's type variables are rigid: the value's own scheme must
    /// instantiate to the signature type with each variable held abstract,
    /// and abstract types are compared through their implementation. This
    /// rejects `val coerce : a -> b` implemented by `fun coerce x = x`,
    /// and a non-generalized value exported at a polymorphic type.
    fn check_matches_signature(
        &mut self,
        name: &str,
        scheme: &Scheme,
        spec_ty: &Type,
        spec: &mut Annotation,
        span: Span,
    ) -> Result<(), TypeError> {
        // A leading quote marks an internal rigid variable, never a source
        // type name. The annotation's row remains flexible.
        let rigid: HashMap<u32, Type> = spec
            .tyvars
            .iter()
            .map(|(tv, &v)| (v, Type::Con(format!("'{tv}"))))
            .collect();
        #[cfg(any(test, feature = "check-generalization"))]
        let env_vars = self.env_free_vars();
        // Everything this check creates is one level deeper than the
        // environment, so the variables of these types at or below the outer
        // level belong to the environment. One that unification binds to a
        // type mentioning a rigid variable means the value is not polymorphic
        // in it (for example, a weak type variable).
        let (unified, escaped) = self.at_inner_level(|this| {
            let revealed = this
                .reveal_abstract_types(spec_ty, spec, span)
                .unwrap_or_else(|_| Type::unit());
            let expected = this.substitute_vars(&revealed, &rigid);
            let actual = this.instantiate(scheme);
            let mut outer_vars = actual.free_vars();
            outer_vars.extend(this.apply(&expected).free_vars());
            outer_vars.retain(|&v| this.levels[v as usize] < this.level);
            let unified = this.unify(&actual, &expected, span);
            let escaped = outer_vars
                .iter()
                .any(|&v| mentions_rigid_var(&this.apply(&Type::Var(v))));
            (unified, escaped)
        });
        unified.map_err(|e| {
            self.err(
                &format!("value {name} does not match its signature: {}", e.message),
                span,
            )
        })?;
        #[cfg(any(test, feature = "check-generalization"))]
        assert!(
            self.work_exhausted()
                || escaped
                    == env_vars
                        .iter()
                        .any(|&v| mentions_rigid_var(&self.apply_with(&Type::Var(v), false))),
            "rigid escape by levels disagrees for {name}"
        );
        if escaped {
            return Err(self.err(
                &format!(
                    "value {name} is less polymorphic than its signature type {}",
                    self.substitute_vars(spec_ty, &rigid)
                ),
                span,
            ));
        }
        Ok(())
    }

    /// Replace abstract types introduced by signature ascription with their
    /// implementation types. An implementation that is an alias takes the
    /// row of the annotation `ann`, as a use of the alias would.
    fn reveal_abstract_types(
        &mut self,
        ty: &Type,
        ann: &mut Annotation,
        span: Span,
    ) -> Result<Type, TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Alias,
            span,
        };
        self.charge_at(context, 1)?;
        Ok(match ty {
            Type::Con(name) => match self.names.abstract_impls.get(name).cloned() {
                Some(impl_name) => self.named_type(&impl_name, vec![], ann, span),
                None => self.copy_type(ty, context)?,
            },
            Type::App(name, args) => {
                let args = args
                    .iter()
                    .map(|a| self.reveal_abstract_types(a, ann, span))
                    .collect::<Result<_, _>>()?;
                match self.names.abstract_impls.get(name).cloned() {
                    Some(impl_name) => self.named_type(&impl_name, args, ann, span),
                    None => {
                        self.charge_at(context, name.len())?;
                        Type::App(name.clone(), args)
                    }
                }
            }
            Type::Arrow(a, b, row) => {
                let a = self.reveal_abstract_types(a, ann, span)?;
                let b = self.reveal_abstract_types(b, ann, span)?;
                Type::arrow(a, b, self.copy_type(row, context)?)
            }
            Type::Record(fields) => Self::map_record(fields, |label, ty| {
                self.charge_at(context, 1 + label.len())?;
                self.reveal_abstract_types(ty, ann, span)
            })?,
            Type::Tuple(ts) => Type::Tuple(
                ts.iter()
                    .map(|t| self.reveal_abstract_types(t, ann, span))
                    .collect::<Result<_, _>>()?,
            ),
            Type::Row(..) | Type::Var(_) => self.copy_type(ty, context)?,
        })
    }

    /// The type named `name` applied to `args`, expanding type aliases.
    fn named_type(
        &mut self,
        name: &str,
        args: Vec<Type>,
        ann: &mut Annotation,
        span: Span,
    ) -> Type {
        if let Some((params, row, body)) = self.alias_definition(name, span) {
            self.instantiate_alias(&body, &params, row, &args, ann, span)
        } else {
            let canonical = self
                .names
                .type_identities
                .get(name)
                .map_or(name, String::as_str);
            if args.is_empty() {
                Type::Con(canonical.to_string())
            } else {
                Type::App(canonical.to_string(), args)
            }
        }
    }

    // ── Expression inference ─────────────────────────────────────────

    fn infer_projection(
        &mut self,
        receiver: &Expr,
        label: Symbol,
        label_span: Span,
        span: Span,
    ) -> Result<Type, TypeError> {
        let inferred = self.infer_expr(receiver)?;
        // Follow links without copying all the fields just to select one.
        let mut ty = &inferred;
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span: receiver.span,
        };
        while let Type::Var(id) = ty {
            self.charge_at(context, 1)?;
            let Some(next) = self.subst.get(id) else {
                break;
            };
            ty = next;
        }
        let name = self.interner.resolve(label);
        let Type::Record(fields) = ty else {
            return Err(match ty {
                Type::Var(_) => self.err("cannot infer record shape; annotate the receiver with its complete record type", receiver.span),
                _ => self.err("field projection requires a record", receiver.span),
            });
        };
        let context = WorkContext {
            construct: WorkConstruct::Inference,
            span: label_span,
        };
        // A comparison inspects at most the bytes of the requested label.
        self.charge_at(
            context,
            (1 + name.len()).saturating_mul(fields.len().checked_ilog2().unwrap_or(0) as usize + 2),
        )?;
        let slot = fields
            .binary_search_by(|(field, _)| field.as_str().cmp(name))
            .map_err(|_| self.err(&format!("unknown record field '{name}'"), label_span))?;
        let projected = self.copy_type(&fields[slot].1, context)?;
        self.codegen.projection_slots.insert(span, slot);
        Ok(projected)
    }

    fn infer_expr(&mut self, expr: &Expr) -> Result<Type, TypeError> {
        match &expr.kind {
            ExprKind::IntLit(_) => Ok(Type::int()),
            ExprKind::FloatLit(_) => Ok(Type::float()),
            ExprKind::WordLit(_) => Ok(Type::word()),
            ExprKind::StringLit(_) => Ok(Type::string()),
            ExprKind::CharLit(_) => Ok(Type::char()),
            ExprKind::BoolLit(_) => Ok(Type::bool()),
            ExprKind::Unit => Ok(Type::unit()),

            ExprKind::Var(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(scheme) = self.lookup(name) {
                    let ty = self.apply(&scheme.ty);
                    let vars = scheme.vars.clone();
                    Ok(self.instantiate_applied(ty, &vars))
                } else {
                    Err(self.err(&unbound_message(name), expr.span))
                }
            }
            ExprKind::Constructor(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(scheme) = self.visible_constructor(name) {
                    let ty = self.apply(&scheme.ty);
                    let vars = scheme.vars.clone();
                    Ok(self.instantiate_applied(ty, &vars))
                } else {
                    Err(self.err(&format!("unknown constructor: {name}"), expr.span))
                }
            }

            ExprKind::Record(fields) => self.infer_record(fields, expr.span, Self::infer_expr),
            ExprKind::Project(receiver, label, label_span) => {
                self.infer_projection(receiver, *label, *label_span, expr.span)
            }
            ExprKind::Tuple(elems) => {
                let tys: Vec<Type> = elems
                    .iter()
                    .map(|e| self.infer_expr(e))
                    .collect::<Result<_, _>>()?;
                Ok(Type::Tuple(tys))
            }
            ExprKind::List(elems) => {
                // Same inference and unification order as the nested
                // `e1 :: (e2 :: ... :: [])` this literal stands for.
                let elem_tys: Vec<Type> = elems
                    .iter()
                    .map(|e| self.infer_expr(e))
                    .collect::<Result<_, _>>()?;
                let mut list_ty = Type::list(self.fresh());
                for elem_ty in elem_tys.into_iter().rev() {
                    let cons_ty = Type::list(elem_ty);
                    self.unify(&list_ty, &cons_ty, expr.span)?;
                    list_ty = cons_ty;
                }
                Ok(list_ty)
            }
            ExprKind::Cons(hd, tl) => {
                let hd_ty = self.infer_expr(hd)?;
                let tl_ty = self.infer_expr(tl)?;
                let list_ty = Type::list(hd_ty);
                self.unify(&tl_ty, &list_ty, expr.span)?;
                Ok(list_ty)
            }

            ExprKind::BinOp(op, lhs, rhs) => self.infer_binop(*op, lhs, rhs, expr.span),

            ExprKind::UnaryNeg(e) => {
                let ty = self.infer_expr(e)?;
                self.overload(ty.clone(), Overload::Neg(e.span), expr.span)?;
                Ok(ty)
            }
            ExprKind::Not(_) => {
                unreachable!("desugared to if-then-else")
            }
            ExprKind::Template { .. } => unreachable!("desugared to its lowered form"),

            ExprKind::App(func, arg) => {
                let func_ty = self.infer_expr(func)?;
                let arg_ty = self.infer_expr(arg)?;
                let result = self.fresh();
                let expected = self.arrow(arg_ty, result.clone());
                self.unify(&func_ty, &expected, expr.span)?;
                Ok(result)
            }

            ExprKind::Fn(pat, body) => {
                self.push_scope();
                let (param_ty, bindings) = self.infer_pat(pat)?;
                for (name, ty) in bindings {
                    self.bind(name, Scheme::mono(ty));
                }
                let body_ty = self.infer_expr(body)?;
                self.pop_scope();
                // Check exhaustiveness for the fn pattern
                let resolved = self.apply(&param_ty);
                self.check_exhaustiveness(&[pat], &resolved, expr.span)?;
                Ok(self.arrow(param_ty, body_ty))
            }

            ExprKind::If(cond, then_br, else_br) => {
                let cond_ty = self.infer_expr(cond)?;
                self.unify(&cond_ty, &Type::bool(), cond.span)?;
                let then_ty = self.infer_expr(then_br)?;
                let else_ty = self.infer_expr(else_br)?;
                self.unify(&then_ty, &else_ty, expr.span)?;
                Ok(then_ty)
            }

            ExprKind::Let(decls, body) => {
                self.push_scope();
                for d in decls {
                    self.infer_decl(d)?;
                }
                let ty = self.infer_expr(body)?;
                self.pop_scope();
                Ok(ty)
            }

            ExprKind::Case(scrutinee, branches) => {
                let scrut_ty = self.infer_expr(scrutinee)?;
                let result_var = self.fresh();
                for (pat, body) in branches {
                    self.push_scope();
                    let (pat_ty, bindings) = self.infer_pat(pat)?;
                    self.unify_record_sites(
                        &pat_ty,
                        &scrut_ty,
                        pat.span,
                        Some(RecordSite::Pat(pat)),
                        Some(RecordSite::Expr(scrutinee)),
                    )?;
                    for (name, ty) in bindings {
                        self.bind(name, Scheme::mono(ty));
                    }
                    let body_ty = self.infer_expr(body)?;
                    self.unify(&body_ty, &result_var, body.span)?;
                    self.pop_scope();
                }
                // Exhaustiveness and redundancy checking
                let resolved = self.apply(&scrut_ty);
                self.charge_at(
                    WorkContext {
                        construct: WorkConstruct::Pattern,
                        span: expr.span,
                    },
                    branches.len(),
                )?;
                let pats: Vec<&Pat> = branches.iter().map(|(p, _)| p).collect();
                self.check_exhaustiveness(&pats, &resolved, expr.span)?;
                Ok(result_var)
            }

            ExprKind::Ann(e, ty_expr) => {
                let inferred = self.infer_expr(e)?;
                let declared = self.resolve_type_expr(ty_expr, &mut Annotation::default())?;
                self.unify_record_sites(
                    &inferred,
                    &declared,
                    expr.span,
                    Some(RecordSite::Expr(e)),
                    Some(RecordSite::Type(ty_expr)),
                )?;
                Ok(declared)
            }

            ExprKind::Paren(e) => self.infer_expr(e),

            ExprKind::Perform(sym, arg) => {
                let name = self.interner.resolve(*sym).to_string();
                let arg_ty = self.infer_expr(arg)?;
                if let Some((declared_arg, declared_res)) =
                    self.names.effect_sigs.get(&name).cloned()
                {
                    self.unify(&arg_ty, &declared_arg, expr.span)?;
                    Ok(declared_res)
                } else {
                    Err(self.err(&format!("undeclared effect: {name}"), expr.span))
                }
            }

            ExprKind::Handle {
                body,
                return_var,
                return_body,
                handlers,
            } => {
                let body_ty = self.infer_expr(body)?;
                self.push_scope();
                let return_var_name = self.interner.resolve(*return_var).to_string();
                self.bind(return_var_name, Scheme::mono(body_ty.clone()));
                let return_ty = self.infer_expr(return_body)?;
                self.pop_scope();
                for handler in handlers {
                    self.push_scope();
                    let effect_name = self.interner.resolve(handler.effect_name).to_string();
                    let (payload_ty, effect_result_ty) = self
                        .names
                        .effect_sigs
                        .get(&effect_name)
                        .cloned()
                        .ok_or_else(|| {
                            self.err(&format!("undeclared effect: {effect_name}"), handler.span)
                        })?;
                    let payload_var_name = self.interner.resolve(handler.payload_var).to_string();
                    self.bind(payload_var_name, Scheme::mono(payload_ty));
                    let cont_ty = self.arrow(effect_result_ty, body_ty.clone());
                    let cont_var_name = self.interner.resolve(handler.cont_var).to_string();
                    self.bind(cont_var_name, Scheme::mono(cont_ty));
                    let handler_ty = self.infer_expr(&handler.body)?;
                    self.unify(&handler_ty, &return_ty, handler.body.span)?;
                    self.pop_scope();
                }
                Ok(return_ty)
            }

            ExprKind::Resume(cont, arg) => {
                let cont_ty = self.infer_expr(cont)?;
                let arg_ty = self.infer_expr(arg)?;
                let result_ty = self.fresh();
                let expected = self.arrow(arg_ty, result_ty.clone());
                self.unify(&cont_ty, &expected, expr.span)?;
                Ok(result_ty)
            }
        }
    }

    fn infer_binop(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
    ) -> Result<Type, TypeError> {
        let lhs_ty = self.infer_expr(lhs)?;
        let rhs_ty = self.infer_expr(rhs)?;

        let (expected_lhs, expected_rhs, result) = match op {
            BinOp::Pipe => unreachable!("pipeline is desugared to application"),

            // Generic arithmetic: resolve via unification
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                self.unify(&lhs_ty, &rhs_ty, span)?;
                self.overload(lhs_ty.clone(), Overload::Numeric("arithmetic"), span)?;
                return Ok(lhs_ty);
            }

            // Generic comparison: resolve via unification, return bool
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                self.unify(&lhs_ty, &rhs_ty, span)?;
                self.overload(lhs_ty, Overload::Numeric("comparison"), span)?;
                return Ok(Type::bool());
            }

            // Type-specific int ops (kept for safety)
            BinOp::AddInt | BinOp::SubInt | BinOp::MulInt | BinOp::DivInt | BinOp::ModInt => {
                (Type::int(), Type::int(), Type::int())
            }
            BinOp::LtInt | BinOp::GtInt | BinOp::LeInt | BinOp::GeInt => {
                (Type::int(), Type::int(), Type::bool())
            }

            // Type-specific word ops (kept for safety)
            BinOp::AddWord | BinOp::SubWord | BinOp::MulWord | BinOp::DivWord | BinOp::ModWord => {
                (Type::word(), Type::word(), Type::word())
            }
            BinOp::LtWord | BinOp::GtWord | BinOp::LeWord | BinOp::GeWord => {
                (Type::word(), Type::word(), Type::bool())
            }

            BinOp::ConcatStr => (Type::string(), Type::string(), Type::string()),
            BinOp::Andalso | BinOp::Orelse => {
                unreachable!("desugared to if-then-else")
            }
            BinOp::Eq | BinOp::Ne => {
                self.unify(&lhs_ty, &rhs_ty, span)?;
                self.overload(lhs_ty, Overload::Equality, span)?;
                return Ok(Type::bool());
            }
        };

        self.unify(&lhs_ty, &expected_lhs, lhs.span)?;
        self.unify(&rhs_ty, &expected_rhs, rhs.span)?;
        Ok(result)
    }

    /// Check an overloaded operator on an operand of type `ty`. A concrete
    /// type is checked now; a type still unknown waits in `pending` for
    /// later code to decide it.
    fn overload(&mut self, ty: Type, op: Overload, span: Span) -> Result<(), TypeError> {
        let pending = PendingOverload { ty, op, span };
        if !self.check_overload(&pending, false)? {
            // Not generalized before the end of the top-level declaration,
            // so one later use decides it for every use.
            let ty = self.apply(&pending.ty);
            self.lower_levels(&ty, TOP_LEVEL);
            self.pending.push(pending);
        }
        Ok(())
    }

    /// At the end of a top-level declaration: every pending operator must
    /// have been decided by now.
    fn finish_overloads(&mut self) -> Result<(), TypeError> {
        for pending in std::mem::take(&mut self.pending) {
            self.check_overload(&pending, true)?;
        }
        Ok(())
    }

    /// Check one overloaded operator. Returns false when its operand type
    /// is still unknown, unless `last`: at the end of the declaration an
    /// unknown operand type is an error. Hiko never picks a default.
    fn check_overload(&mut self, p: &PendingOverload, last: bool) -> Result<bool, TypeError> {
        let resolved = self.apply(&p.ty);
        if let Overload::Equality = p.op {
            if resolved.is_equality() {
                return Ok(true);
            }
            if !resolved.may_be_equality() {
                return Err(self.err(
                    &format!(
                        "= and <> require equality types, found {}",
                        self.display(&resolved)
                    ),
                    p.err_span(),
                ));
            }
            if !last {
                return Ok(false);
            }
            return Err(self.err(
                "cannot tell what type = or <> compares here: nothing in this \
                 declaration decides the type of its operands, and equality needs a \
                 known type; add a type annotation",
                p.err_span(),
            ));
        }
        let message = match &resolved {
            Type::Var(_) if !last => return Ok(false),
            Type::Var(_) => format!(
                "cannot tell whether this {} operator is on {}: nothing in this \
                 declaration decides its operand type; add a type annotation, such as \
                 (x : Int)",
                p.op.name(),
                p.op.allowed_text()
            ),
            Type::Con(n) if p.op.allowed().contains(&n.as_str()) => {
                self.codegen.expr_types.insert(p.span, resolved);
                return Ok(true);
            }
            Type::Con(_) if resolved == Type::word() => {
                "cannot negate word value, words are unsigned".to_string()
            }
            other => {
                let (name, verb) = match p.op {
                    Overload::Neg(_) => ("~".to_string(), "requires"),
                    _ => (format!("{} operators", p.op.name()), "require"),
                };
                format!(
                    "{name} {verb} {}, found {}",
                    p.op.allowed_text(),
                    self.display(other)
                )
            }
        };
        Err(self.err(&message, p.err_span()))
    }

    // ── Pattern inference ────────────────────────────────────────────

    fn infer_pat(&mut self, pat: &Pat) -> Result<(Type, Vec<(String, Type)>), TypeError> {
        let (ty, bindings) = self.infer_pat_inner(pat)?;
        // Check for duplicate variable binders
        let mut seen = HashSet::new();
        for (name, _) in &bindings {
            if name != "_" && !seen.insert(name.clone()) {
                return Err(self.err(&format!("duplicate variable in pattern: {name}"), pat.span));
            }
        }
        Ok((ty, bindings))
    }

    fn infer_pat_inner(&mut self, pat: &Pat) -> Result<(Type, Vec<(String, Type)>), TypeError> {
        match &pat.kind {
            PatKind::Wildcard => Ok((self.fresh(), vec![])),
            PatKind::Var(sym) => {
                let name = self.interner.resolve(*sym).to_string();
                let ty = self.fresh();
                Ok((ty.clone(), vec![(name, ty)]))
            }
            PatKind::IntLit(_) => Ok((Type::int(), vec![])),
            PatKind::FloatLit(_) => Ok((Type::float(), vec![])),
            PatKind::WordLit(_) => Ok((Type::word(), vec![])),
            PatKind::StringLit(_) => Ok((Type::string(), vec![])),
            PatKind::CharLit(_) => Ok((Type::char(), vec![])),
            PatKind::BoolLit(_) => Ok((Type::bool(), vec![])),
            PatKind::Unit => Ok((Type::unit(), vec![])),

            PatKind::Record(fields) => {
                let mut all_bindings = Vec::new();
                let ty = self.infer_record(fields, pat.span, |this, field| {
                    let (ty, bindings) = this.infer_pat_inner(field)?;
                    all_bindings.extend(bindings);
                    Ok(ty)
                })?;
                Ok((ty, all_bindings))
            }
            PatKind::Tuple(pats) => {
                let mut tys = Vec::new();
                let mut all_bindings = Vec::new();
                for p in pats {
                    let (ty, bindings) = self.infer_pat_inner(p)?;
                    tys.push(ty);
                    all_bindings.extend(bindings);
                }
                Ok((Type::Tuple(tys), all_bindings))
            }
            PatKind::List(pats) => {
                assert!(
                    pats.is_empty(),
                    "non-empty list pattern should be desugared to Cons"
                );
                Ok((Type::list(self.fresh()), vec![]))
            }
            PatKind::Cons(hd, tl) => {
                let (hd_ty, mut bindings) = self.infer_pat_inner(hd)?;
                let (tl_ty, tl_bindings) = self.infer_pat_inner(tl)?;
                bindings.extend(tl_bindings);
                let list_ty = Type::list(hd_ty);
                self.unify(&tl_ty, &list_ty, pat.span)?;
                Ok((list_ty, bindings))
            }

            PatKind::Constructor(sym, payload) => {
                let name = self.interner.resolve(*sym).to_string();
                let scheme = self
                    .visible_constructor(&name)
                    .cloned()
                    .ok_or_else(|| self.err(&format!("unknown constructor: {name}"), pat.span))?;
                let con_ty = self.instantiate(&scheme);
                match payload {
                    None => Ok((con_ty, vec![])),
                    Some(payload_pat) => {
                        let result = self.fresh();
                        let (payload_ty, bindings) = self.infer_pat_inner(payload_pat)?;
                        let expected = self.arrow(payload_ty, result.clone());
                        self.unify(&con_ty, &expected, pat.span)?;
                        Ok((result, bindings))
                    }
                }
            }

            PatKind::Ann(p, ty_expr) => {
                let (pat_ty, bindings) = self.infer_pat_inner(p)?;
                let declared = self.resolve_type_expr(ty_expr, &mut Annotation::default())?;
                self.unify_record_sites(
                    &pat_ty,
                    &declared,
                    pat.span,
                    Some(RecordSite::Pat(p)),
                    Some(RecordSite::Type(ty_expr)),
                )?;
                Ok((declared, bindings))
            }
            PatKind::As(sym, p) => {
                let name = self.interner.resolve(*sym).to_string();
                let (pat_ty, mut bindings) = self.infer_pat_inner(p)?;
                bindings.push((name, pat_ty.clone()));
                Ok((pat_ty, bindings))
            }
            PatKind::Paren(p) => self.infer_pat_inner(p),
        }
    }

    // ── Type expression resolution ───────────────────────────────────

    /// An alias body with its parameters replaced by `args` and its row
    /// variable by the using annotation's.
    fn instantiate_alias(
        &mut self,
        body: &Type,
        params: &[u32],
        row: Option<u32>,
        args: &[Type],
        ann: &mut Annotation,
        span: Span,
    ) -> Type {
        let context = WorkContext {
            construct: WorkConstruct::Alias,
            span,
        };
        let previous = self.work_context.replace(Some(context));
        let result = (|| {
            let mut mapping: HashMap<u32, Type> = params
                .iter()
                .copied()
                .zip(args)
                .map(|(param, arg)| {
                    self.charge_at(context, 1)?;
                    Ok((param, self.copy_type(arg, context)?))
                })
                .collect::<Result<_, TypeError>>()?;
            if let Some(row) = row {
                self.charge_at(context, 1)?;
                mapping.insert(row, Type::Var(self.annotation_row(ann)));
            }
            if mapping.is_empty() {
                self.copy_type(body, context)
            } else {
                self.substitute_vars_checked(body, &mapping)
            }
        })();
        self.work_context.set(previous);
        result.unwrap_or_else(|_| Type::unit())
    }

    fn resolve_type_expr_strict(
        &mut self,
        ty_expr: &TypeExpr,
        ann: &mut Annotation,
    ) -> Result<Type, TypeError> {
        self.resolve_type_expr_inner(ty_expr, ann, true)
    }

    fn resolve_type_expr(
        &mut self,
        ty_expr: &TypeExpr,
        ann: &mut Annotation,
    ) -> Result<Type, TypeError> {
        self.resolve_type_expr_inner(ty_expr, ann, false)
    }

    fn resolve_type_expr_inner(
        &mut self,
        ty_expr: &TypeExpr,
        ann: &mut Annotation,
        strict_tyvars: bool,
    ) -> Result<Type, TypeError> {
        match &ty_expr.kind {
            TypeExprKind::Named(sym) => {
                let name = self.interner.resolve(*sym);
                if Type::is_source_primitive(name) {
                    return Ok(Type::Con(name.to_owned()));
                }
                // Check type aliases (0-arg)
                if let Some((params, row, body)) = self.alias_definition(name, ty_expr.span) {
                    if params.is_empty() {
                        return Ok(self.instantiate_alias(&body, &[], row, &[], ann, ty_expr.span));
                    }
                    return Err(self.err(
                        &format!("type {name} expects {} argument(s)", params.len()),
                        ty_expr.span,
                    ));
                }
                // Check type constructors (0-arg)
                if let Some(&arity) = self.names.type_arities.get(name) {
                    if arity == 0 {
                        return Ok(Type::Con(
                            self.names
                                .type_identities
                                .get(name)
                                .map_or(name, String::as_str)
                                .to_string(),
                        ));
                    }
                    if name == "Pid" {
                        return Err(self.err(
                            "Pid needs its child's result type, as in Pid(Int); use Pid(a) in a polymorphic wrapper",
                            ty_expr.span,
                        ));
                    }
                    return Err(self.err(
                        &format!("type {name} expects {arity} argument(s)"),
                        ty_expr.span,
                    ));
                }
                Err(self.err(&format!("unknown type: {name}"), ty_expr.span))
            }
            TypeExprKind::Var(sym) => {
                let name = self.interner.resolve(*sym);
                if let Some(&v) = ann.tyvars.get(name) {
                    Ok(Type::Var(v))
                } else if strict_tyvars {
                    Err(self.err(&format!("unbound type variable: {name}"), ty_expr.span))
                } else {
                    let name = name.to_string();
                    let v = self.fresh_id();
                    ann.tyvars.insert(name, v);
                    Ok(Type::Var(v))
                }
            }
            TypeExprKind::App(sym, args) => {
                let name = self.interner.resolve(*sym).to_string();
                if Type::is_source_primitive(&name) {
                    return Err(self.err(
                        &format!("type {name} expects 0 argument(s), got {}", args.len()),
                        ty_expr.span,
                    ));
                }
                let resolved_args: Vec<Type> = args
                    .iter()
                    .map(|a| self.resolve_type_expr_inner(a, ann, strict_tyvars))
                    .collect::<Result<_, _>>()?;
                // Check alias
                if let Some((param_vars, row, body)) = self.alias_definition(&name, ty_expr.span) {
                    if param_vars.len() != resolved_args.len() {
                        return Err(self.err(
                            &format!(
                                "type {name} expects {} argument(s), got {}",
                                param_vars.len(),
                                resolved_args.len()
                            ),
                            ty_expr.span,
                        ));
                    }
                    return Ok(self.instantiate_alias(
                        &body,
                        &param_vars,
                        row,
                        &resolved_args,
                        ann,
                        ty_expr.span,
                    ));
                }
                // Check type constructor
                if let Some(&arity) = self.names.type_arities.get(&name) {
                    if arity != resolved_args.len() {
                        return Err(self.err(
                            &format!(
                                "type {name} expects {arity} argument(s), got {}",
                                resolved_args.len()
                            ),
                            ty_expr.span,
                        ));
                    }
                    let canonical = self
                        .names
                        .type_identities
                        .get(&name)
                        .cloned()
                        .unwrap_or(name);
                    return Ok(Type::App(canonical, resolved_args));
                }
                Err(self.err(&format!("unknown type constructor: {name}"), ty_expr.span))
            }
            TypeExprKind::Arrow(a, b) => {
                let a = self.resolve_type_expr_inner(a, ann, strict_tyvars)?;
                let b = self.resolve_type_expr_inner(b, ann, strict_tyvars)?;
                let row = self.annotation_row(ann);
                Ok(Type::arrow(a, b, Type::open_row(row)))
            }
            TypeExprKind::Record(fields) => {
                self.infer_record(fields, ty_expr.span, |this, field| {
                    this.resolve_type_expr_inner(field, ann, strict_tyvars)
                })
            }
            TypeExprKind::Tuple(ts) => {
                let resolved: Vec<Type> = ts
                    .iter()
                    .map(|t| self.resolve_type_expr_inner(t, ann, strict_tyvars))
                    .collect::<Result<_, _>>()?;
                Ok(Type::Tuple(resolved))
            }
            TypeExprKind::Paren(t) => self.resolve_type_expr_inner(t, ann, strict_tyvars),
        }
    }

    // ── Helpers ──────────────────────────────────────────────────────

    fn charge_pattern_copy(&self, pat: &Pat, span: Span) -> Result<(), TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Pattern,
            span,
        };
        self.charge_at(context, 1)?;
        match &pat.kind {
            PatKind::StringLit(s) => self.charge_at(context, s.len())?,
            PatKind::Record(fields) => {
                self.charge_at(context, fields.len())?;
                for field in fields {
                    self.charge_pattern_copy(&field.value, span)?;
                }
            }
            PatKind::Tuple(ps) | PatKind::List(ps) => {
                self.charge_at(context, ps.len())?;
                for p in ps {
                    self.charge_pattern_copy(p, span)?;
                }
            }
            PatKind::Cons(a, b) => {
                self.charge_pattern_copy(a, span)?;
                self.charge_pattern_copy(b, span)?;
            }
            PatKind::Constructor(_, Some(p)) | PatKind::As(_, p) | PatKind::Paren(p) => {
                self.charge_pattern_copy(p, span)?
            }
            PatKind::Ann(p, ty) => {
                self.charge_pattern_copy(p, span)?;
                self.charge_type_expr_copy(ty, context)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn charge_type_expr_copy(&self, ty: &TypeExpr, context: WorkContext) -> Result<(), TypeError> {
        self.charge_at(context, 1)?;
        match &ty.kind {
            TypeExprKind::Record(fields) => {
                self.charge_at(context, fields.len())?;
                for field in fields {
                    self.charge_type_expr_copy(&field.value, context)?;
                }
            }
            TypeExprKind::App(_, ts) | TypeExprKind::Tuple(ts) => {
                self.charge_at(context, ts.len())?;
                for t in ts {
                    self.charge_type_expr_copy(t, context)?;
                }
            }
            TypeExprKind::Arrow(a, b) => {
                self.charge_type_expr_copy(a, context)?;
                self.charge_type_expr_copy(b, context)?;
            }
            TypeExprKind::Paren(t) => self.charge_type_expr_copy(t, context)?,
            _ => {}
        }
        Ok(())
    }

    fn type_info_for(&self, ty: &Type) -> TypeInfo<'_> {
        match ty {
            Type::Con(name) => match name.as_str() {
                "Bool" => TypeInfo::bool_type(),
                "Unit" => TypeInfo::unit_type(),
                "Int" | "Float" | "Word" | "String" | "Char" => TypeInfo::infinite(),
                _ => {
                    if let Some(cons) = self.datatype_constructors.get(name) {
                        TypeInfo::adt_type(name, cons)
                    } else {
                        TypeInfo::infinite()
                    }
                }
            },
            Type::App(name, _) => {
                if name == "list" {
                    TypeInfo::list_type()
                } else if let Some(cons) = self.datatype_constructors.get(name) {
                    TypeInfo::adt_type(name, cons)
                } else {
                    TypeInfo::infinite()
                }
            }
            Type::Tuple(elems) => TypeInfo::tuple_type(elems.len()),
            Type::Record(fields) => TypeInfo::tuple_type(fields.len()),
            Type::Var(_) => TypeInfo::infinite(), // unconstrained, assume infinite
            Type::Arrow(..) | Type::Row(..) => TypeInfo::infinite(),
        }
    }

    fn check_exhaustiveness(
        &mut self,
        pats: &[&Pat],
        ty: &Type,
        span: Span,
    ) -> Result<(), TypeError> {
        let context = WorkContext {
            construct: WorkConstruct::Pattern,
            span,
        };
        self.charge_at(context, 3)?;
        let type_info = self.type_info_for(ty);
        let result = exhaustive::check_match(
            pats,
            &type_info,
            &self.names.constructor_tags,
            &self.names.constructor_aliases,
            &self.datatype_constructors,
            &self.interner,
            &|| self.charge_at(context, 1),
        )?;
        if !result.exhaustive {
            return Err(self.err("non-exhaustive match", span));
        }
        for idx in result.redundant_clauses {
            self.warnings.push(Warning {
                message: format!("redundant match clause (clause {})", idx + 1),
                span: pats[idx].span,
            });
        }
        Ok(())
    }

    fn display(&self, ty: &Type) -> String {
        self.apply(ty).display_with(&self.extension_type_names)
    }

    fn err(&self, message: &str, span: Span) -> TypeError {
        TypeError {
            message: message.to_string(),
            span,
        }
    }

    pub fn lookup_type(&self, name: &str) -> Option<Scheme> {
        self.lookup(name).map(|s| self.apply_scheme(s))
    }

    /// Check if a constructor name exists.
    pub fn has_constructor(&self, name: &str) -> bool {
        self.names.constructors.contains_key(name)
    }

    /// Get the tag for a constructor, if it exists.
    pub fn constructor_tag(&self, name: &str) -> Option<u16> {
        self.names.constructor_tags.get(name).copied()
    }

    /// Get the scheme for a constructor, if it exists.
    pub fn constructor_scheme(&self, name: &str) -> Option<&Scheme> {
        self.names.constructors.get(name)
    }

    /// Constructor metadata survives inference scopes for codegen and
    /// exhaustiveness; source references still require a visible binding.
    fn visible_constructor(&self, name: &str) -> Option<&Scheme> {
        self.names
            .constructors
            .get(name)
            .filter(|_| self.lookup(name).is_some())
    }

    /// Check if a value binding name exists.
    pub fn has_value(&self, name: &str) -> bool {
        self.lookup(name).is_some()
    }

    /// Bind an alias for a value: make `alias_name` resolve to the same
    /// type scheme as `target_name`.
    pub fn bind_value_alias(&mut self, alias_name: &str, target_name: &str) -> Result<(), String> {
        let scheme = self
            .lookup(target_name)
            .cloned()
            .ok_or_else(|| format!("import alias: '{}' not found in module scope", target_name))?;
        let scheme = self.apply_scheme(&scheme);
        self.bind(alias_name.to_string(), scheme);
        Ok(())
    }

    /// Bind an alias for a constructor: make `alias_name` resolve to the same
    /// constructor as `target_name`. Also copies tag and arity metadata.
    pub fn bind_constructor_alias(
        &mut self,
        alias_name: &str,
        target_name: &str,
    ) -> Result<(), String> {
        let scheme = self
            .visible_constructor(target_name)
            .cloned()
            .ok_or_else(|| format!("import alias: constructor '{}' not found", target_name))?;
        if self.names.constructors.contains_key(alias_name) {
            return Err(format!(
                "import alias: '{}' conflicts with an existing constructor",
                alias_name
            ));
        }
        self.names
            .constructors
            .insert(alias_name.to_string(), scheme.clone());
        self.bind(alias_name.to_string(), scheme);
        if let Some(&tag) = self.names.constructor_tags.get(target_name) {
            self.names
                .constructor_tags
                .insert(alias_name.to_string(), tag);
        }
        let canonical = self
            .names
            .constructor_aliases
            .get(target_name)
            .cloned()
            .unwrap_or_else(|| target_name.to_string());
        self.names
            .constructor_aliases
            .insert(alias_name.to_string(), canonical);
        Ok(())
    }
}

/// `{labels | tail}` with an applied `tail`: a row tail is merged in, so
/// the result's tail is a variable or absent. Both label lists are sorted,
/// so they merge without sorting again.
fn extend_row(labels: &[String], tail: Type) -> Type {
    match tail {
        Type::Row(more, rest) => {
            let mut all = Vec::with_capacity(labels.len() + more.len());
            let (mut i, mut j) = (0, 0);
            while i < labels.len() || j < more.len() {
                let take_left = j == more.len() || (i < labels.len() && labels[i] <= more[j]);
                let next = if take_left {
                    i += 1;
                    &labels[i - 1]
                } else {
                    j += 1;
                    &more[j - 1]
                };
                if all.last() != Some(next) {
                    all.push(next.clone());
                }
            }
            Type::Row(all, rest)
        }
        tail => Type::Row(labels.to_vec(), Some(Box::new(tail))),
    }
}

/// Checks that generalization by levels agrees with its definition, which
/// walks the environment. Slow; only in tests and with the
/// `check-generalization` feature.
#[cfg(any(test, feature = "check-generalization"))]
impl InferCtx {
    /// Levels must generalize exactly the variables of `ty` that are free
    /// nowhere in the environment.
    fn check_levels_agree(&self, ty: &Type, vars: &[u32]) {
        // Past the work limit, `apply` returns placeholders and the
        // declaration fails anyway.
        if self.work_exhausted() {
            return;
        }
        let env_vars = self.env_free_vars();
        let expected: Vec<u32> = ty
            .free_vars()
            .into_iter()
            .filter(|v| !env_vars.contains(v))
            .collect();
        assert_eq!(
            vars, expected,
            "generalization by levels disagrees for {ty}"
        );
    }

    /// The variables free in the environment, found by walking it.
    fn env_free_vars(&self) -> HashSet<u32> {
        let mut vars = HashSet::new();
        for scope in &self.names.scopes {
            for scheme in scope.values() {
                for v in self.apply_with(&scheme.ty, false).free_vars() {
                    if !scheme.vars.contains(&v) {
                        vars.insert(v);
                    }
                }
            }
        }
        for (arg_ty, result_ty) in self.names.effect_sigs.values() {
            vars.extend(self.apply_with(arg_ty, false).free_vars());
            vars.extend(self.apply_with(result_ty, false).free_vars());
        }
        // Undecided operators' operands are not generalized: `overload`
        // lowers them to the top level. Counting them here keeps this walk
        // in step with that; generalization itself never reads `pending`.
        for pending in &self.pending {
            vars.extend(self.apply_with(&pending.ty, false).free_vars());
        }
        vars
    }
}

/// Whether `ty` contains a rigid signature type variable, which
/// `check_matches_signature` represents as a constructor named `'a`.
fn mentions_rigid_var(ty: &Type) -> bool {
    match ty {
        Type::Con(name) => name.starts_with('\''),
        Type::Var(_) => false,
        Type::Arrow(a, b, _) => mentions_rigid_var(a) || mentions_rigid_var(b),
        Type::Row(..) => false,
        Type::Tuple(ts) | Type::App(_, ts) => ts.iter().any(mentions_rigid_var),
        Type::Record(fields) => fields.iter().any(|(_, t)| mentions_rigid_var(t)),
    }
}

fn is_syntactic_value(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::WordLit(_)
        | ExprKind::StringLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_)
        | ExprKind::Fn(_, _) => true,
        ExprKind::Tuple(elems) | ExprKind::List(elems) => elems.iter().all(is_syntactic_value),
        ExprKind::Record(fields) => fields.iter().all(|f| is_syntactic_value(&f.value)),
        ExprKind::Cons(hd, tl) => is_syntactic_value(hd) && is_syntactic_value(tl),
        ExprKind::App(func, arg) => {
            matches!(&func.kind, ExprKind::Constructor(_)) && is_syntactic_value(arg)
        }
        ExprKind::Ann(e, _) => is_syntactic_value(e),
        _ => false,
    }
}

/// A builtin left out of this build is reported with the Cargo feature that
/// provides it, rather than as an ordinary unbound name.
fn unbound_message(name: &str) -> String {
    match hiko_builtin_meta::missing_builtin_feature(name) {
        Some(feature) => format!(
            "builtin `{name}` is not in this build of hiko; enable cargo feature `{feature}`"
        ),
        None => match hiko_builtin_meta::builtin_meta(name).map(|meta| meta.surface) {
            Some(
                hiko_builtin_meta::BuiltinSurface::ModuleOnly { replacement, .. }
                | hiko_builtin_meta::BuiltinSurface::RuntimeOnly { replacement, .. },
            ) => {
                // `Std.Json.parse` names both the import and the call form.
                let import = replacement
                    .rsplit_once('.')
                    .map_or(replacement, |(module, _)| module);
                let call = replacement.split_once('.').map_or(replacement, |(_, c)| c);
                format!("builtin `{name}` is internal; import {import} and use {call}")
            }
            _ => format!("unbound variable: {name}"),
        },
    }
}

#[cfg(test)]
mod tests;
