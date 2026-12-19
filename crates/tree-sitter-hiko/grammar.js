function record(member) {
  return seq("{", optional(seq(member, repeat(seq(",", member)))), "}");
}

const escape = /\\(x[0-9a-fA-F]{2}|[ntr0\\"])/;

const PREC = {
  annotation: 1,
  pipe: 2,
  orelse: 3,
  andalso: 4,
  compare: 5,
  cons: 6,
  add: 7,
  mul: 8,
  unary: 9,
  application: 10,
  type_arrow: 1,
  type_tuple: 2,
  type_application: 3,
};

// A trailing if/fn/case/handle closes the enclosing chain. In resume, the
// continuation's exit state is also the argument's entry state. Rust clears
// closed on return from parse_expr, not on entry. Only the first operand
// inherits it: once a chain can continue, its right side starts normally.
//
//                        exits bounded     exits open
//   normal entry         ordinary          open
//   inherited closed     reset             stopped
function variant($, prefix) {
  return name => prefix ? alias($[prefix + name], $[name]) : $[name];
}

function withTail(name, build) {
  function rule(first, left, right, operand) {
    return $ => build($, variant($, first), variant($, left), variant($, right), $[operand]);
  }
  return {
    [name]: rule("", "", "", "_bounded_operand"),
    [`_open_${name}`]: rule("_open_", "", "_open_", "_open_operand"),
    [`_reset_${name}`]: rule("_reset_", "_reset_", "", "_reset_operand"),
    [`_stopped_${name}`]: rule("_stopped_", "_reset_", "_open_", "_stopped_operand"),
  };
}

function resume(bounded, open, normalArg, closedArg) {
  return seq("resume", choice(
    seq(field("continuation", bounded), field("argument", normalArg)),
    seq(field("continuation", open), field("argument", closedArg)),
  ));
}

function projection($, base, chain) {
  return prec.left(seq(
    field("receiver", choice(base, alias(chain, $.field_projection))),
    ".", field("label", $.record_label),
  ));
}

function prefixed(argument) {
  return prec(PREC.unary, seq(
    field("operator", choice("~", "not")), field("argument", argument),
  ));
}

function annotated(expression, type) {
  return choice(prec.right(PREC.annotation, seq(
    field("expression", expression), ":", field("type", type),
  )), expression);
}

function withFirst(name, build, child = null) {
  return {
    [name]: $ => build($, child ? $[child] : $._expression),
    [`_inherited_${name}`]: $ => build($, child ? variant($, "_inherited_")(child) : $._inherited_expression),
  };
}

module.exports = grammar({
  name: "hiko",

  extras: $ => [
    /\s+/,
    $.comment,
  ],

  word: $ => $.identifier,

  // _error_sentinel is never used: it is valid only during error recovery.
  externals: $ => [
    $.record_label, $._hole_open, $.type_variable, $._binder, $._comment_body,
    $.integer_literal, $.float_literal, $.word_literal, $._error_sentinel,
  ],

  supertypes: $ => [
    $._declaration,
    $._expression,
    $._pattern,
    $._type_expression,
  ],

  rules: {
    source_file: $ => repeat($._declaration),

    // Require the final delimiter even when the scanner reaches EOF.
    comment: $ => seq($._comment_body, token.immediate("*)")),

    _declaration: $ => choice(
      $.value_declaration,
      $.value_rec_declaration,
      $.function_declaration,
      $.datatype_declaration,
      $.type_alias_declaration,
      $.local_declaration,
      $.import_declaration,
      $.signature_declaration,
      $.structure_declaration,
      $.effect_declaration,
    ),

    ...withFirst("value_declaration", ($, first) => seq(
      "val",
      field("pattern", $._pattern),
      "=",
      field("value", first),
    )),

    ...withFirst("value_rec_declaration", ($, first) => seq(
      "val",
      "rec",
      field("name", $.identifier),
      "=",
      field("value", first),
    ), "fn_expression"),

    ...withFirst("function_declaration", ($, first) => seq(
      "fun",
      first,
      repeat(seq("and", $.function_binding)),
    ), "function_binding"),

    ...withFirst("function_binding", ($, first) => seq(
      field("name", $.identifier),
      first,
      repeat(seq("|", field("name", $.identifier), $.function_clause)),
    ), "function_clause"),

    ...withFirst("function_clause", ($, first) => seq(
      repeat1(field("parameter", $.atomic_pattern)),
      "=",
      field("body", first),
    )),

    datatype_declaration: $ => seq(
      "datatype",
      field("name", $.upper_identifier),
      optional(field("type_parameters", $.type_parameters)),
      "=",
      optional("|"),
      $.constructor_declaration,
      repeat(seq("|", $.constructor_declaration)),
    ),

    constructor_declaration: $ => seq(
      field("name", $.upper_identifier),
      optional(seq("of", field("payload", $._type_expression))),
    ),

    type_alias_declaration: $ => seq(
      "type",
      field("name", $.upper_identifier),
      choice(
        seq(optional(field("type_parameters", $.type_parameters)), "=", field("value", $._type_expression)),
        seq("=", field("value", $.integer_range)),
      ),
    ),

    integer_range: $ => seq(
      "Int", "range", field("lower", $.integer_bound), "..", field("upper", $.integer_bound),
    ),

    integer_bound: $ => choice(
      seq(optional("~"), $.integer_literal),
      seq("Int", ".", choice("min", "max")),
    ),

    local_declaration: $ => seq(
      "local",
      repeat($._declaration),
      "in",
      repeat($._declaration),
      "end",
    ),

    import_declaration: $ => seq(
      "import",
      field("package", $._import_package_name),
      ".",
      field("module", $.upper_identifier),
      repeat(seq(".", field("module", $.upper_identifier))),
      optional(field("exposures", $.import_exposure_list)),
    ),

    import_exposure_list: $ => seq(
      "(",
      field("name", $.exposed_import_name),
      repeat(seq(",", field("name", $.exposed_import_name))),
      ")",
    ),

    exposed_import_name: $ => choice(
      $.identifier,
      $.upper_identifier,
      $.exposed_import_type,
    ),

    exposed_import_type: $ => seq("type", field("name", $.upper_identifier)),

    signature_declaration: $ => seq(
      "signature",
      field("name", $.upper_identifier),
      "=",
      "sig",
      repeat($.signature_specification),
      "end",
    ),

    signature_specification: $ => choice(
      seq(
        "type",
        field("name", $.upper_identifier),
        optional(field("type_parameters", $.type_parameters)),
      ),
      seq(
        "val",
        field("name", $.identifier),
        ":",
        field("type", $._type_expression),
      ),
    ),

    structure_declaration: $ => seq(
      "structure",
      field("name", $.upper_identifier),
      optional(seq(field("ascription_operator", choice(":", ":>")), field("signature", $.upper_identifier))),
      "=",
      "struct",
      repeat($._declaration),
      "end",
    ),

    effect_declaration: $ => seq(
      "effect",
      field("name", $.upper_identifier),
      optional(seq("of", field("payload", $._type_expression))),
    ),

    _expression: $ => $.annotated_expression,

    _pipe_tail: $ => choice($.pipe_expression, alias($._open_pipe_expression, $.pipe_expression)),

    annotated_expression: $ => annotated($._pipe_tail, $._type_expression),

    ...withTail("pipe_expression", ($, first, left, right) => choice(
      prec.left(PREC.pipe, seq(
        field("left", left("pipe_expression")),
        "|>",
        field("right", right("orelse_expression")),
      )),
      first("orelse_expression"),
    )),

    ...withTail("orelse_expression", ($, first, left, right) => choice(
      prec.right(PREC.orelse, seq(
        field("left", left("andalso_expression")),
        "orelse",
        field("right", right("orelse_expression")),
      )),
      first("andalso_expression"),
    )),

    ...withTail("andalso_expression", ($, first, left, right) => choice(
      prec.right(PREC.andalso, seq(
        field("left", left("comparison_expression")),
        "andalso",
        field("right", right("andalso_expression")),
      )),
      first("comparison_expression"),
    )),

    ...withTail("comparison_expression", ($, first, left, right) => choice(
      prec.left(PREC.compare, seq(
        field("left", left("cons_expression")),
        field("operator", $.comparison_operator),
        field("right", right("cons_expression")),
      )),
      first("cons_expression"),
    )),

    comparison_operator: _ => choice(
      "=",
      "<>",
      "<",
      ">",
      "<=",
      ">=",
    ),

    ...withTail("cons_expression", ($, first, left, right) => choice(
      prec.right(PREC.cons, seq(
        field("head", left("additive_expression")),
        "::",
        field("tail", right("cons_expression")),
      )),
      first("additive_expression"),
    )),

    ...withTail("additive_expression", ($, first, left, right) => choice(
      prec.left(PREC.add, seq(
        field("left", left("additive_expression")),
        field("operator", $.additive_operator),
        field("right", right("multiplicative_expression")),
      )),
      first("multiplicative_expression"),
    )),

    additive_operator: _ => choice("+", "-", "^"),

    ...withTail("multiplicative_expression", ($, first, left, right) => choice(
      prec.left(PREC.mul, seq(
        field("left", left("multiplicative_expression")),
        field("operator", $.multiplicative_operator),
        field("right", right("unary_expression")),
      )),
      first("unary_expression"),
    )),

    multiplicative_operator: _ => choice("*", "/", "mod"),

    ...withTail("application_expression", ($, first, left, right, operand) => choice(
      prec.left(PREC.application, seq(
        field("function", left("application_expression")),
        field("argument", right("application_argument")),
      )),
      operand,
    )),

    application_argument: $ => choice(
      $.prefixed_argument,
      $.application_atom,
    ),

    _open_application_argument: $ => alias($._open_prefixed_argument, $.prefixed_argument),

    // Unlike a leading prefix, an argument prefix takes just one postfix operand.
    prefixed_argument: $ => prefixed($._bounded_operand),
    _open_prefixed_argument: $ => prefixed($._open_operand),

    ...withTail("unary_expression", ($, first) => choice(
      prefixed(first("unary_expression")),
      first("application_expression"),
    )),

    _inherited_expression: $ => alias($._inherited_annotated_expression, $.annotated_expression),
    _inherited_annotated_expression: $ => annotated(choice(
      alias($._reset_pipe_expression, $.pipe_expression),
      alias($._stopped_pipe_expression, $.pipe_expression),
    ), $._type_expression),

    _stopped_operand: $ => choice(
      alias($._stopped_atom, $.application_atom),
      alias($._inherited_fn_expression, $.fn_expression),
      alias($._inherited_if_expression, $.if_expression),
      alias($._inherited_case_expression, $.case_expression),
      alias($._inherited_handle_expression, $.handle_expression),
      alias($._stopped_perform_expression, $.perform_expression),
      alias($._stopped_resume_expression, $.resume_expression),
    ),

    _stopped_atom: $ => choice(
      $._simple_base, $.upper_identifier,
      alias($.qualified_constructor, $.qualified_name),
      alias($._empty_list, $.list_expression), alias($._empty_record, $.record_expression),
    ),
    _empty_list: _ => seq("[", "]"),
    _empty_record: _ => seq("{", "}"),

    _reset_operand: $ => choice(
      alias($._inherited_let_expression, $.let_expression),
      alias($._reset_let_projection, $.field_projection),
      alias($._reset_perform_expression, $.perform_expression),
      alias($._reset_resume_expression, $.resume_expression),
      alias($._reset_atom, $.application_atom),
    ),
    _reset_atom: $ => choice($._reset_base, alias($._reset_projection, $.field_projection)),
    _reset_base: $ => choice(
      alias($._inherited_parenthesized_expression, $.parenthesized_expression),
      alias($._inherited_tuple_expression, $.tuple_expression),
      alias($._inherited_list_expression, $.list_expression),
      alias($._inherited_record_expression, $.record_expression),
    ),
    _reset_projection: $ => projection($, $._reset_base, $._reset_projection),

    _open_operand: $ => choice(
      $.if_expression,
      $.case_expression,
      $.fn_expression,
      $.handle_expression,
      alias($._open_perform_expression, $.perform_expression),
      alias($._open_resume_expression, $.resume_expression),
    ),

    _bounded_operand: $ => choice(
      $.let_expression,
      alias($._let_projection, $.field_projection),
      $.perform_expression,
      $.resume_expression,
      $.application_atom,
    ),

    application_atom: $ => choice(
      $._projection_base,
      $.upper_identifier,
      alias($.qualified_constructor, $.qualified_name),
      $.field_projection,
    ),

    field_projection: $ => projection($, $._projection_base, $.field_projection),
    _let_projection: $ => projection($, $.let_expression, $._let_projection),

    _literal: $ => choice(
      $.integer_literal,
      $.float_literal,
      $.word_literal,
      $.string_literal,
      $.char_literal,
      $.boolean_literal,
    ),

    _simple_base: $ => choice(
      $._literal,
      $.template,
      $.unit_expression,
      $.identifier,
      alias($._qualified_value, $.qualified_name),
    ),

    _projection_base: $ => choice(
      $._simple_base,
      $.tuple_expression,
      $.list_expression,
      $.record_expression,
      $.parenthesized_expression,
    ),

    _qualified_value: $ => seq(
      field("head", $.upper_identifier),
      repeat(seq(".", field("tail", $.upper_identifier))),
      ".",
      field("tail", $.identifier),
    ),

    _inherited_list_expression: $ => seq(
      "[", field("element", $._inherited_expression), repeat(seq(",", field("element", $._expression))), "]",
    ),
    _inherited_record_expression: $ => seq(
      "{", alias($._inherited_expression_field, $.expression_field), repeat(seq(",", $.expression_field)), "}",
    ),
    record_expression: $ => record($.expression_field),
    ...withFirst("expression_field", ($, first) => seq(
      field("label", $.record_label), "=", field("value", first),
    )),

    ...withFirst("if_expression", ($, first) => seq(
      "if",
      field("condition", first),
      "then",
      field("consequence", $._expression),
      "else",
      field("alternative", $._expression),
    )),

    // In a let, the first value or function body clears closed. Declarations
    // without an expression (including nested locals) pass it through.
    _stopped_declaration: $ => choice(
      $.datatype_declaration, $.type_alias_declaration, $.import_declaration, $.effect_declaration,
      alias($._stopped_local, $.local_declaration),
    ),
    _stopped_local: $ => seq(
      "local", repeat($._stopped_declaration), "in", repeat($._stopped_declaration), "end",
    ),
    _reset_declarations: $ => seq(
      repeat($._stopped_declaration),
      choice(
        alias($._inherited_value_declaration, $.value_declaration),
        alias($._inherited_value_rec_declaration, $.value_rec_declaration),
        alias($._inherited_function_declaration, $.function_declaration),
        alias($._reset_local, $.local_declaration),
      ),
      repeat($._declaration),
    ),
    _reset_local: $ => seq("local", choice(
      seq($._reset_declarations, "in", repeat($._declaration)),
      seq(repeat($._stopped_declaration), "in", $._reset_declarations),
    ), "end"),
    _inherited_let_expression: $ => seq("let", choice(
      seq($._reset_declarations, "in", field("body", $._expression)),
      seq(repeat($._stopped_declaration), "in", field("body", $._inherited_expression)),
    ), "end"),
    _reset_let_projection: $ => projection(
      $, alias($._inherited_let_expression, $.let_expression), $._reset_let_projection,
    ),

    let_expression: $ => seq(
      "let",
      repeat($._declaration),
      "in",
      field("body", $._expression),
      "end",
    ),

    ...withFirst("case_expression", ($, first) => prec.right(seq(
      "case",
      field("scrutinee", first),
      "of",
      optional("|"),
      choice(
        seq($.case_arm, repeat(seq("|", $.case_arm))),
        seq($.range_arm, "|", $.range_fallback),
      ),
    ))),

    range_arm: $ => seq(
      field("binder", alias($._binder, $.identifier)), "in", field("target", $.type_name),
      "=>", field("body", $._expression),
    ),

    range_fallback: $ => seq(
      field("binder", choice(alias($._binder, $.identifier), $.wildcard)), "=>", field("body", $._expression),
    ),

    case_arm: $ => seq(
      field("pattern", $._pattern),
      "=>",
      field("body", $._expression),
    ),

    ...withFirst("fn_expression", ($, first) => seq(
      "fn",
      field("parameter", $._pattern),
      "=>",
      field("body", first),
    )),

    ...withTail("perform_expression", ($, first, left, right, operand) => seq(
      "perform",
      field("effect", $.upper_identifier),
      field("argument", operand),
    )),

    ...withFirst("handle_expression", ($, first) => prec.right(seq(
      "handle",
      field("body", first),
      "with",
      "return",
      field("return_variable", $.handler_variable),
      "=>",
      field("return_body", $._expression),
      repeat(seq("|", $.effect_handler)),
    ))),

    effect_handler: $ => seq(
      field("effect", $.upper_identifier),
      field("payload", $.handler_variable),
      field("continuation", $.handler_variable),
      "=>",
      field("body", $._expression),
    ),

    resume_expression: $ => resume(
      $._bounded_operand, $._open_operand, $._bounded_operand, $._reset_operand,
    ),
    _open_resume_expression: $ => resume(
      $._bounded_operand, $._open_operand, $._open_operand, $._stopped_operand,
    ),
    _reset_resume_expression: $ => resume(
      $._reset_operand, $._stopped_operand, $._bounded_operand, $._reset_operand,
    ),
    _stopped_resume_expression: $ => resume(
      $._reset_operand, $._stopped_operand, $._open_operand, $._stopped_operand,
    ),

    ...withFirst("tuple_expression", ($, first) => seq(
      "(",
      field("first", first),
      ",",
      field("second", $._expression),
      repeat(seq(",", field("rest", $._expression))),
      ")",
    )),

    list_expression: $ => seq(
      "[",
      optional(seq(
        field("element", $._expression),
        repeat(seq(",", field("element", $._expression))),
      )),
      "]",
    ),

    ...withFirst("parenthesized_expression", ($, first) => seq(
      "(",
      first,
      ")",
    )),

    unit_expression: _ => seq("(", ")"),

    _pattern: $ => $.annotated_pattern,

    annotated_pattern: $ => choice(
      prec.right(PREC.annotation, seq(
        field("pattern", $.as_pattern),
        ":",
        field("type", $._type_expression),
      )),
      $.as_pattern,
    ),

    as_pattern: $ => choice(
      prec.right(seq(
        field("name", alias($._binder, $.identifier)),
        "as",
        field("pattern", $.as_pattern),
      )),
      $.cons_pattern,
    ),

    cons_pattern: $ => choice(
      prec.right(PREC.cons, seq(
        field("head", $.application_pattern),
        "::",
        field("tail", $.cons_pattern),
      )),
      $.application_pattern,
    ),

    application_pattern: $ => choice(
      prec.left(seq(
        field("constructor", choice($.qualified_constructor, $.upper_identifier)),
        field("argument", $.atomic_pattern),
      )),
      $.atomic_pattern,
    ),

    atomic_pattern: $ => choice(
      $.wildcard,
      alias($._binder, $.identifier),
      $.qualified_constructor,
      $.upper_identifier,
      $.negative_integer_pattern,
      $.negative_float_pattern,
      $._literal,
      $.unit_pattern,
      $.tuple_pattern,
      $.list_pattern,
      $.record_pattern,
      $.parenthesized_pattern,
    ),

    tuple_pattern: $ => seq(
      "(",
      field("first", $._pattern),
      ",",
      field("second", $._pattern),
      repeat(seq(",", field("rest", $._pattern))),
      ")",
    ),

    list_pattern: $ => seq(
      "[",
      optional(seq(
        field("element", $._pattern),
        repeat(seq(",", field("element", $._pattern))),
      )),
      "]",
    ),

    record_pattern: $ => record($.pattern_field),
    pattern_field: $ => seq(
      field("label", $.record_label), "=", field("value", $._pattern),
    ),

    parenthesized_pattern: $ => seq(
      "(",
      $._pattern,
      ")",
    ),

    unit_pattern: _ => seq("(", ")"),

    negative_integer_pattern: $ => seq("~", $.integer_literal),
    negative_float_pattern: $ => seq("~", $.float_literal),

    _type_expression: $ => $.arrow_type,

    arrow_type: $ => choice(
      prec.right(PREC.type_arrow, seq(
        field("domain", $.tuple_type),
        "->",
        field("codomain", $.arrow_type),
      )),
      $.tuple_type,
    ),

    tuple_type: $ => choice(
      prec.left(PREC.type_tuple, seq(
        field("left", $.tuple_type),
        "*",
        field("right", $._type_atom),
      )),
      $._type_atom,
    ),

    _type_atom: $ => choice(
      $.parenthesized_type,
      $.record_type,
      $.type_variable,
      $.type_name,
      $.type_application,
    ),

    type_application: $ => prec(PREC.type_application, seq(
      field("constructor", $.type_name),
      "(",
      field("argument", $._type_expression),
      repeat(seq(",", field("argument", $._type_expression))),
      ")",
    )),

    record_type: $ => record($.type_field),
    type_field: $ => seq(
      field("label", $.record_label), ":", field("value", $._type_expression),
    ),

    parenthesized_type: $ => seq(
      "(",
      $._type_expression,
      ")",
    ),

    type_parameters: $ => seq(
      "(",
      field("parameter", $.type_variable),
      repeat(seq(",", field("parameter", $.type_variable))),
      ")",
    ),

    type_name: $ => choice(
      $._type_head,
      $.qualified_type_name,
    ),

    // At an alias RHS, Int may also start an ordinary type path.
    _type_head: $ => choice($.upper_identifier, alias("Int", $.upper_identifier)),

    qualified_type_name: $ => seq(
      $._type_head,
      repeat1(seq(".", $.upper_identifier)),
    ),

    qualified_constructor: $ => seq(
      field("head", $.upper_identifier),
      repeat1(seq(".", field("tail", $.upper_identifier))),
    ),

    handler_variable: $ => choice(
      $.identifier,
      $.wildcard,
    ),

    _import_package_name: $ => choice(
      $.upper_identifier,
      $.internal_package_identifier,
    ),

    wildcard: _ => "_",

    boolean_literal: _ => choice("true", "false"),

    identifier: _ => /([a-z][a-zA-Z0-9_]*|_[a-zA-Z0-9_]+)/,
    internal_package_identifier: _ => /__[A-Za-z][a-zA-Z0-9_]*/,
    upper_identifier: _ => /[A-Z][a-zA-Z0-9_]*/,
    string_literal: _ => token(seq('"', repeat(choice(/[^"\\]+/, escape)), '"')),
    char_literal: _ => token(seq('#"', choice(/[^\\]/, escape), '"')),
    // Every part is an immediate token, so whitespace and `(* ... *)`
    // inside a template are text, not extras.
    template: $ => seq(
      '$"',
      repeat(choice(
        $.template_text,
        $.escape_sequence,
        $.brace_escape,
        $.hole,
      )),
      token.immediate('"'),
    ),
    template_text: _ => token.immediate(prec(1, /[^"\\{}]+/)),
    escape_sequence: _ => token.immediate(escape),
    brace_escape: _ => token.immediate(choice("{{", "}}")),
    hole: $ => seq(
      // The scanner checks the name and closing brace before opening.
      alias($._hole_open, "{"),
      field("name", alias(token.immediate(/[a-z][a-zA-Z0-9_]*/), $.identifier)),
      token.immediate("}"),
    ),
  },
});
