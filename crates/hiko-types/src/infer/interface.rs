//! Source-visible interfaces. No private namespace or type arena is copied.
use super::*;
use hiko_builtin_meta::{AbiPayload, AbiPrimitive, DatatypeAbi};

type Alias = (Vec<u32>, Option<u32>, Type);

#[derive(Debug)]
struct ExportedType {
    arity: usize,
    identity: Option<String>,
    alias: Option<Alias>,
}

/// A successfully inferred source's own public declarations and explicit
/// re-exports. Schemes refer to the shared arena; installation neither resets
/// inference nor elaborates the source again.
#[derive(Debug)]
pub struct SourceInterface {
    source_id: u64,
    values: HashMap<String, Scheme>,
    constructors: HashMap<String, (String, u16)>,
    types: HashMap<String, ExportedType>,
    effects: HashMap<String, (Type, Type, Span)>,
}

impl SourceInterface {
    /// Used by codegen to select exactly the same exports, not all bindings
    /// left in the source's namespace after its dependencies were compiled.
    pub fn value_names(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// Resolve an exposure only within this source's signature. A source may
    /// wrap its declarations in a differently named structure; never derive
    /// that structure's name from the import path or the caller's namespace.
    pub fn exposed_value_name(&self, name: &str) -> Result<&str, String> {
        if let Some((key, _)) = self.values.get_key_value(name) {
            return Ok(key);
        }
        let mut matches = self
            .values
            .keys()
            .filter(|key| key.rsplit('.').next() == Some(name));
        let Some(key) = matches.next() else {
            return Err(format!("does not export '{name}'"));
        };
        if matches.next().is_some() {
            return Err(format!(
                "has ambiguous export '{name}'; use the qualified names instead"
            ));
        }
        Ok(key)
    }

    pub fn effect_declarations(&self) -> impl Iterator<Item = (&str, Span)> {
        self.effects
            .iter()
            .map(|(name, (_, _, span))| (name.as_str(), *span))
    }
}

impl SourceNames {
    /// `None` is reserved for compiler-owned ABI sources; every ordinary
    /// source, including the entry, gets a compilation-unique identity.
    /// `canonical_module` names the verified Std module this source is, so its
    /// datatypes can take their native layouts after validation.
    pub fn for_source(source_id: Option<u64>, canonical_module: Option<&'static str>) -> Self {
        Self {
            source_id,
            canonical_module,
            ..Self::default()
        }
    }

    /// The native layouts this verified Std module must declare.
    pub(super) fn canonical_abis(&self) -> impl Iterator<Item = &'static DatatypeAbi> + '_ {
        hiko_builtin_meta::DATATYPE_ABIS
            .iter()
            .filter(|abi| self.canonical_module == Some(abi.module))
    }

    /// The native layout a datatype with this name must match, if any.
    pub(super) fn canonical_abi(&self, type_name: &str) -> Option<&'static DatatypeAbi> {
        self.canonical_abis()
            .find(|abi| abi.source_name == type_name)
    }

    pub(super) fn identity(&self, name: &str) -> String {
        match self.source_id {
            Some(id) => format!("$source{id}:{name}"),
            None => name.to_string(),
        }
    }
}

impl InferCtx {
    /// Codegen interface copies consume this same compilation-wide budget.
    pub fn charge_interface_work(&self, amount: usize, span: Span) -> Result<(), TypeError> {
        self.charge_at(Self::interface_context(span), amount)
    }

    fn interface_context(span: Span) -> WorkContext {
        WorkContext {
            construct: WorkConstruct::Inference,
            span,
        }
    }

    fn copy_interface_name(&self, name: &str, context: WorkContext) -> Result<String, TypeError> {
        self.charge_at(context, 1 + name.len())?;
        Ok(name.to_string())
    }

    fn copy_interface_scheme(
        &self,
        scheme: &Scheme,
        context: WorkContext,
    ) -> Result<Scheme, TypeError> {
        self.charge_at(context, 1 + scheme.vars.len())?;
        Ok(Scheme {
            vars: scheme.vars.clone(),
            ty: self.copy_type(&scheme.ty, context)?,
        })
    }

    fn copy_interface_alias(
        &self,
        alias: &Alias,
        context: WorkContext,
    ) -> Result<Alias, TypeError> {
        self.charge_at(context, 1 + alias.0.len())?;
        Ok((alias.0.clone(), alias.1, self.copy_type(&alias.2, context)?))
    }

    pub fn export_source_interface(
        &self,
        source_id: u64,
        decls: &[Decl],
    ) -> Result<SourceInterface, TypeError> {
        let span = decls.last().map_or(Span::dummy(), |decl| decl.span);
        let context = Self::interface_context(span);
        let mut public_types = HashSet::new();
        let mut public_effects = HashMap::new();
        self.collect_public_metadata(decls, &mut public_types, &mut public_effects, context)?;
        let mut interface = SourceInterface {
            source_id,
            values: HashMap::new(),
            constructors: HashMap::new(),
            types: HashMap::new(),
            effects: HashMap::new(),
        };
        // Hidden signature implementations and generated symbols are not
        // source-spellable. Imported names and raw host basis are not exports.
        for (name, scheme) in &self.names.scopes[0] {
            self.charge_at(context, 1)?;
            if name.contains('$')
                || self.names.value_origins.contains_key(name)
                || self.names.basis_values.contains(name)
            {
                continue;
            }
            interface.values.insert(
                self.copy_interface_name(name, context)?,
                self.copy_interface_scheme(scheme, context)?,
            );
            if let Some(canonical) = self.names.constructor_aliases.get(name) {
                let tag = self.names.constructor_tags[name];
                interface.constructors.insert(
                    self.copy_interface_name(name, context)?,
                    (self.copy_interface_name(canonical, context)?, tag),
                );
            }
        }
        for (name, &arity) in &self.names.type_arities {
            self.charge_at(context, 1)?;
            if !public_types.contains(name)
                || name.contains('$')
                || self.names.type_origins.contains_key(name)
            {
                continue;
            }
            let identity = self.names.type_identities.get(name);
            let alias = self.names.type_aliases.get(name);
            if identity.is_none() && alias.is_none() {
                continue;
            }
            interface.types.insert(
                self.copy_interface_name(name, context)?,
                ExportedType {
                    arity,
                    identity: identity
                        .map(|id| self.copy_interface_name(id, context))
                        .transpose()?,
                    alias: alias
                        .map(|a| self.copy_interface_alias(a, context))
                        .transpose()?,
                },
            );
        }
        for (name, &declaration_span) in &public_effects {
            self.charge_at(context, 1)?;
            if name.contains('$') {
                continue;
            }
            let (arg, result) = self
                .names
                .effect_declarations
                .get(&declaration_span)
                .ok_or_else(|| {
                    self.err(
                        &format!("missing public effect declaration: {name}"),
                        declaration_span,
                    )
                })?;
            interface.effects.insert(
                self.copy_interface_name(name, context)?,
                (
                    self.copy_type(arg, context)?,
                    self.copy_type(result, context)?,
                    declaration_span,
                ),
            );
        }
        for abi in self.names.canonical_abis() {
            if self
                .names
                .type_identities
                .get(abi.source_name)
                .map(String::as_str)
                != Some(abi.type_key)
            {
                return Err(self.err(
                    &format!(
                        "{} must declare the native {} datatype",
                        abi.module, abi.source_name
                    ),
                    span,
                ));
            }
        }
        Ok(interface)
    }

    fn collect_public_metadata(
        &self,
        decls: &[Decl],
        types: &mut HashSet<String>,
        effects: &mut HashMap<String, Span>,
        context: WorkContext,
    ) -> Result<(), TypeError> {
        for decl in decls {
            self.charge_at(context, 1)?;
            let (symbol, is_effect) = match &decl.kind {
                DeclKind::Datatype(dt) => (dt.name, false),
                DeclKind::TypeAlias(ta) => (ta.name, false),
                DeclKind::AbstractType(dt) => (dt.name, false),
                DeclKind::Effect(symbol, _) => (*symbol, true),
                DeclKind::Local(_, body) => {
                    self.collect_public_metadata(body, types, effects, context)?;
                    continue;
                }
                _ => continue,
            };
            let name = self.copy_interface_name(self.interner.resolve(symbol), context)?;
            if is_effect {
                effects.insert(name, decl.span);
            } else {
                types.insert(name);
            }
        }
        Ok(())
    }

    /// A conflict is checked before publication. A failed budget reservation
    /// aborts the compilation; it never grants authority to retry/continue.
    pub fn install_source_interface(
        &mut self,
        interface: &SourceInterface,
        span: Span,
    ) -> Result<(), TypeError> {
        let context = Self::interface_context(span);
        let values = interface
            .values
            .keys()
            .map(|name| (name, &self.names.value_origins, "binding"));
        let types = interface
            .types
            .keys()
            .map(|name| (name, &self.names.type_origins, "type"));
        let effects = interface
            .effects
            .keys()
            .map(|name| (name, &self.names.effect_origins, "effect"));
        for (name, origins, kind) in values.chain(types).chain(effects) {
            self.charge_at(context, 1 + name.len())?;
            if origins
                .get(name)
                .is_some_and(|&id| id != interface.source_id)
            {
                return Err(self.err(
                    &format!("imported {kind} '{name}' conflicts with an existing public import"),
                    span,
                ));
            }
        }
        // Stage only the selected public interface. No caller binding is
        // published until every fallible copy/reservation has succeeded.
        let mut values = Vec::new();
        let mut types = Vec::new();
        let mut effects = Vec::new();
        for (name, scheme) in &interface.values {
            if self.names.value_origins.get(name) == Some(&interface.source_id) {
                continue;
            }
            self.charge_at(context, 6 * (1 + name.len()))?;
            let copied = self.copy_interface_scheme(scheme, context)?;
            let constructor = interface
                .constructors
                .get(name)
                .map(|(canonical, tag)| {
                    self.charge_at(context, 1 + canonical.len())?;
                    Ok((
                        self.copy_interface_name(canonical, context)?,
                        *tag,
                        copied.clone(),
                    ))
                })
                .transpose()?;
            values.push((name.clone(), copied, constructor));
        }
        for (name, ty) in &interface.types {
            if self.names.type_origins.get(name) == Some(&interface.source_id) {
                continue;
            }
            let ty = self.copy_exported_type(ty, name, context)?;
            types.push((name.clone(), ty));
        }
        for (name, (arg, result, _)) in &interface.effects {
            if self.names.effect_origins.get(name) == Some(&interface.source_id) {
                continue;
            }
            self.charge_at(context, 3 * (1 + name.len()))?;
            effects.push((
                name.clone(),
                (
                    self.copy_type(arg, context)?,
                    self.copy_type(result, context)?,
                ),
            ));
        }
        for (name, scheme, constructor) in values {
            self.bind(name.clone(), scheme);
            self.names
                .value_origins
                .insert(name.clone(), interface.source_id);
            if let Some((canonical, tag, constructor_scheme)) = constructor {
                self.names
                    .constructors
                    .insert(name.clone(), constructor_scheme);
                self.names
                    .constructor_aliases
                    .insert(name.clone(), canonical.clone());
                self.names.constructor_tags.insert(name, tag);
                self.names.constructor_tags.insert(canonical, tag);
            }
        }
        for (name, ty) in types {
            self.install_exported_type(name, ty, interface.source_id);
        }
        for (name, pair) in effects {
            self.names.effect_sigs.insert(name.clone(), pair);
            self.names.effect_origins.insert(name, interface.source_id);
        }
        Ok(())
    }

    fn copy_exported_type(
        &self,
        ty: &ExportedType,
        name: &str,
        context: WorkContext,
    ) -> Result<ExportedType, TypeError> {
        self.charge_at(context, 5 * (1 + name.len()))?;
        Ok(ExportedType {
            arity: ty.arity,
            identity: ty
                .identity
                .as_ref()
                .map(|id| self.copy_interface_name(id, context))
                .transpose()?,
            alias: ty
                .alias
                .as_ref()
                .map(|alias| self.copy_interface_alias(alias, context))
                .transpose()?,
        })
    }

    fn install_exported_type(&mut self, name: String, ty: ExportedType, source_id: u64) {
        if let Some(id) = ty.identity {
            self.names.type_identities.insert(name.clone(), id);
        }
        if let Some(alias) = ty.alias {
            self.names.type_aliases.insert(name.clone(), alias);
        }
        self.names.type_arities.insert(name.clone(), ty.arity);
        self.names.type_origins.insert(name, source_id);
    }

    /// Select from this interface alone and preserve the original type identity.
    pub fn bind_source_type(
        &mut self,
        interface: &SourceInterface,
        module: &str,
        name: &str,
        span: Span,
    ) -> Result<(), TypeError> {
        let context = Self::interface_context(span);
        self.charge_at(context, 1 + name.len())?;
        let (exported, ty) = if let Some((key, ty)) = interface.types.get_key_value(name) {
            (key, ty)
        } else {
            let mut selected = None;
            for (key, ty) in &interface.types {
                self.charge_at(context, 1 + key.len())?;
                if key.rsplit('.').next() == Some(name) {
                    if selected.is_some() {
                        return Err(self.err(
                            &format!("import '{module}' has ambiguous type export '{name}'; use a qualified name"),
                            span,
                        ));
                    }
                    selected = Some((key, ty));
                }
            }
            selected.ok_or_else(|| {
                self.err(
                    &format!("import '{module}' does not export type '{name}'"),
                    span,
                )
            })?
        };
        // Top-level types were already installed by the ordinary import.
        if exported == name && self.names.type_origins.get(name) == Some(&interface.source_id) {
            return Ok(());
        }
        if Type::is_source_primitive(name) || self.names.type_arities.contains_key(name) {
            return Err(self.err(
                &format!("exposed type '{name}' from '{module}' conflicts with an existing type"),
                span,
            ));
        }
        let ty = self.copy_exported_type(ty, name, context)?;
        self.install_exported_type(name.to_owned(), ty, interface.source_id);
        Ok(())
    }

    /// Bind the selected signature entry, not a same-spelled caller binding.
    pub fn bind_source_alias(
        &mut self,
        interface: &SourceInterface,
        exported_name: &str,
        alias: &str,
    ) -> Result<(), TypeError> {
        let context = Self::interface_context(Span::dummy());
        let scheme = interface.values.get(exported_name).ok_or_else(|| {
            self.err(
                &format!("source interface does not export '{exported_name}'"),
                context.span,
            )
        })?;
        self.charge_at(context, 6 * (1 + alias.len()))?;
        let scheme = self.copy_interface_scheme(scheme, context)?;
        let constructor = interface
            .constructors
            .get(exported_name)
            .map(|(canonical, tag)| {
                self.copy_interface_name(canonical, context)
                    .map(|canonical| (canonical, *tag))
            })
            .transpose()?;
        if let Some((canonical, tag)) = constructor {
            self.names
                .constructors
                .insert(alias.to_string(), scheme.clone());
            self.names
                .constructor_aliases
                .insert(alias.to_string(), canonical);
            self.names.constructor_tags.insert(alias.to_string(), tag);
        }
        self.bind(alias.to_string(), scheme);
        self.names
            .value_origins
            .insert(alias.to_string(), interface.source_id);
        Ok(())
    }

    /// A datatype in a verified Std module must match its native layout
    /// exactly: parameters, constructor names and order, and each payload's
    /// resolved type. `payloads` holds each constructor's resolved payload.
    pub(super) fn validate_abi_layout(
        &self,
        dt: &DatatypeDecl,
        abi: &DatatypeAbi,
        payloads: &[Option<Type>],
        params: &[u32],
    ) -> Result<(), TypeError> {
        // Checked only after the counts match, so each parameter exists.
        let expected = |payload| match payload {
            AbiPayload::None => None,
            AbiPayload::Param(i) => Some(Type::Var(params[i])),
            AbiPayload::Primitive(primitive) => Some(abi_primitive(primitive)),
        };
        let valid = dt.tyvars.len() == abi.parameters
            && dt.constructors.len() == abi.constructors.len()
            && dt
                .constructors
                .iter()
                .zip(payloads)
                .zip(abi.constructors)
                .all(|((con, payload), layout)| {
                    self.interner.resolve(con.name) == layout.name
                        && *payload == expected(layout.payload)
                });
        if valid {
            return Ok(());
        }
        let short = |name: &'static str| name.rsplit_once('.').map_or(name, |(_, own)| own);
        let param = |i: usize| Type::Var(i as u32).to_string();
        let params = match abi.parameters {
            0 => String::new(),
            n => format!("({})", (0..n).map(param).collect::<Vec<_>>().join(", ")),
        };
        let constructors: Vec<String> = abi
            .constructors
            .iter()
            .map(|con| match con.payload {
                AbiPayload::None => short(con.name).to_string(),
                AbiPayload::Param(i) => format!("{} of {}", short(con.name), param(i)),
                AbiPayload::Primitive(primitive) => {
                    format!("{} of {}", short(con.name), abi_primitive(primitive))
                }
            })
            .collect();
        Err(self.err(
            &format!(
                "{} ABI requires datatype {}{params} = {}, constructors in this order",
                abi.module,
                short(abi.source_name),
                constructors.join(" | ")
            ),
            dt.span,
        ))
    }
}

fn abi_primitive(primitive: AbiPrimitive) -> Type {
    match primitive {
        AbiPrimitive::Int => Type::int(),
        AbiPrimitive::Natural => Type::primitive("natural").unwrap(),
        AbiPrimitive::String => Type::string(),
        AbiPrimitive::Enum(abi) => Type::Con(abi.type_key.into()),
        AbiPrimitive::OffsetEnum(name, abi) => Type::Record(
            [
                ("offset".into(), Type::primitive("natural").unwrap()),
                (name.into(), Type::Con(abi.type_key.into())),
            ]
            .into_iter()
            .collect(),
        ),
        AbiPrimitive::OptionalNatural => Type::App(
            hiko_builtin_meta::OPTION_DATATYPE.type_key.into(),
            vec![Type::primitive("natural").unwrap()],
        ),
        AbiPrimitive::OptionalInt => Type::App(
            hiko_builtin_meta::OPTION_DATATYPE.type_key.into(),
            vec![Type::int()],
        ),
        AbiPrimitive::NaturalRecord(names) => Type::Record(
            names
                .into_iter()
                .map(|name| (name.into(), Type::primitive("natural").unwrap()))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiko_syntax::{desugar::desugar_program, lexer::Lexer, parser::Parser};

    fn prepared() -> (InferCtx, SourceInterface) {
        let program = desugar_program(Parser::new(Lexer::new(
            "datatype T = Empty | Box of Int\nval first = 42\nval second = 99\neffect Ask of Unit\n\
             structure Labels = struct type Pair(a) = a * a end", 0
        ).tokenize().unwrap()).parse_program().unwrap());
        let mut ctx = InferCtx::new();
        ctx.interner = program.interner.clone();
        let mut names = SourceNames::for_source(Some(7), None);
        ctx.swap_source_names(&mut names);
        ctx.infer_program(&program).unwrap();
        let interface = ctx.export_source_interface(7, &program.decls).unwrap();
        ctx.swap_source_names(&mut names);
        (ctx, interface)
    }

    #[test]
    fn source_aliases_use_signature_schemes_and_constructor_identity_not_caller_spelling() {
        let (mut ctx, interface) = prepared();
        ctx.install_source_interface(&interface, Span::dummy())
            .unwrap();
        ctx.bind("first".into(), Scheme::mono(Type::string()));
        ctx.names.constructor_tags.insert("Box".into(), 99);
        ctx.names
            .constructors
            .insert("Box".into(), Scheme::mono(Type::bool()));
        ctx.bind_source_alias(&interface, "first", "answer")
            .unwrap();
        ctx.bind_source_alias(&interface, "Box", "Make").unwrap();
        assert_eq!(ctx.lookup_type("answer").unwrap().ty, Type::int());
        assert_eq!(ctx.names.constructor_tags["Make"], 1);
        assert_eq!(
            ctx.lookup_type("Make").unwrap().ty,
            interface.values["Box"].ty
        );
        assert_eq!(ctx.names.value_origins["answer"], interface.source_id);
        assert_eq!(interface.exposed_value_name("first").unwrap(), "first");
    }

    #[test]
    fn type_selection_charges_search_and_copy_before_publishing() {
        let span = Span::new(1, 21, 25);
        let (mut probe, interface) = prepared();
        probe.install_source_interface(&interface, span).unwrap();
        let start = probe.type_work();
        probe
            .bind_source_type(&interface, "Acme.Labels", "Pair", span)
            .unwrap();
        let complete = probe.type_work();
        assert!(complete > start);
        for limit in start..complete {
            let (mut ctx, interface) = prepared();
            ctx.install_source_interface(&interface, span).unwrap();
            ctx.set_max_type_work(limit);
            let error = ctx
                .bind_source_type(&interface, "Acme.Labels", "Pair", span)
                .unwrap_err();
            assert_eq!(error.span, span);
            assert!(ctx.work_exhausted());
            assert!(!ctx.names.type_arities.contains_key("Pair"));
            assert!(!ctx.names.type_aliases.contains_key("Pair"));
        }
        assert_eq!(probe.names.type_arities["Pair"], 1);
        assert_eq!(probe.names.type_origins["Pair"], interface.source_id);
    }

    #[test]
    fn interface_installation_is_atomic_at_every_budget_boundary_and_exhaustion_sticks() {
        let (mut ctx, interface) = prepared();
        let start = ctx.type_work();
        ctx.install_source_interface(&interface, Span::dummy())
            .unwrap();
        let complete = ctx.type_work();
        assert!(complete > start);
        // Exercise every reservation boundary, including staging several
        // successful copies before a later refusal. No prefix may escape.
        for limit in start..complete {
            let (mut ctx, interface) = prepared();
            ctx.set_max_type_work(limit);
            assert!(
                ctx.install_source_interface(&interface, Span::dummy())
                    .is_err()
            );
            assert!(!ctx.has_value("first"));
            assert!(!ctx.has_value("second"));
            assert!(!ctx.has_constructor("Box"));
            assert!(!ctx.names.type_arities.contains_key("T"));
            assert!(!ctx.names.effect_sigs.contains_key("Ask"));
            ctx.set_max_type_work(u64::MAX);
            assert!(
                ctx.install_source_interface(&interface, Span::dummy())
                    .is_err()
            );
            assert!(ctx.work_exhausted());
        }
        let (mut ctx, interface) = prepared();
        ctx.set_max_type_work(complete);
        ctx.install_source_interface(&interface, Span::dummy())
            .unwrap();
        assert_eq!(ctx.type_work(), complete);
        assert!(ctx.has_value("first"));
        assert!(ctx.has_constructor("Box"));
        // A repeated interface does no deep copies and never resets work.
        ctx.set_max_type_work(u64::MAX);
        let before = ctx.type_work();
        ctx.install_source_interface(&interface, Span::dummy())
            .unwrap();
        assert!(ctx.type_work() > before);
    }
}
