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

// An unparenthesized if/fn/case owns the rest of the expression.
// Propagate that distinction up the right edge only: a left operand or
// function must be bounded. Both variants expose the same node names.
// Only the operation gets a visible node. The tier also accepts tighter terms.
function tier(name, tighter, build) {
  return {
    [`_${name}`]: $ => choice($[name], $[`_${tighter}`]),
    [`_open_${name}`]: $ => choice(
      alias($[`_open_op_${name}`], $[name]),
      $[`_open_${tighter}`],
    ),
    [name]: $ => build($, key => $[`_${key}`]),
    [`_open_op_${name}`]: $ => build($, key => $[`_open_${key}`]),
  };
}

function prefixedArgument(operand) {
  return prec(PREC.unary, seq(
    field("operator", choice("~", "not")),
    field("argument", operand),
  ));
}

module.exports = grammar({
  name: "hiko",

  extras: $ => [
    /\s+/,
    $.comment,
  ],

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
    ),

    value_declaration: $ => seq(
      "val",
      field("pattern", $._pattern),
      "=",
      field("value", $._expression),
    ),

    value_rec_declaration: $ => seq(
      "val",
      "rec",
      field("name", $.identifier),
      "=",
      field("value", $.fn_expression),
    ),

    function_declaration: $ => seq(
      "fun",
      $.function_binding,
      repeat(seq("and", $.function_binding)),
    ),

    function_binding: $ => seq(
      field("name", $.identifier),
      $.function_clause,
      repeat(seq("|", field("name", $.identifier), $.function_clause)),
    ),

    function_clause: $ => seq(
      repeat1(field("parameter", $.atomic_pattern)),
      "=",
      field("body", $._expression),
    ),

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

    _expression: $ => choice($.annotated_expression, $._pipe_tail),

    _pipe_tail: $ => choice($._pipe_expression, $._open_pipe_expression),

    annotated_expression: $ => prec.right(PREC.annotation, seq(
      field("expression", $._pipe_tail),
      ":",
      field("type", $._type_expression),
    )),

    ...tier("pipe_expression", "orelse_expression", ($, tail) =>
      prec.left(PREC.pipe, seq(
        field("left", $._pipe_expression),
        "|>",
        field("right", tail("orelse_expression")),
      )),
    ),

    ...tier("orelse_expression", "andalso_expression", ($, tail) =>
      prec.right(PREC.orelse, seq(
        field("left", $._andalso_expression),
        "orelse",
        field("right", tail("orelse_expression")),
      )),
    ),

    ...tier("andalso_expression", "comparison_expression", ($, tail) =>
      prec.right(PREC.andalso, seq(
        field("left", $._comparison_expression),
        "andalso",
        field("right", tail("andalso_expression")),
      )),
    ),

    ...tier("comparison_expression", "cons_expression", ($, tail) =>
      prec.left(PREC.compare, seq(
        field("left", $._cons_expression),
        field("operator", $.comparison_operator),
        field("right", tail("cons_expression")),
      )),
    ),

    comparison_operator: _ => choice(
      "=",
      "<>",
      "<",
      ">",
      "<=",
      ">=",
    ),

    ...tier("cons_expression", "additive_expression", ($, tail) =>
      prec.right(PREC.cons, seq(
        field("head", $._additive_expression),
        "::",
        field("tail", tail("cons_expression")),
      )),
    ),

    ...tier("additive_expression", "multiplicative_expression", ($, tail) =>
      prec.left(PREC.add, seq(
        field("left", $._additive_expression),
        field("operator", $.additive_operator),
        field("right", tail("multiplicative_expression")),
      )),
    ),

    additive_operator: _ => choice("+", "-", "^"),

    ...tier("multiplicative_expression", "unary_expression", ($, tail) =>
      prec.left(PREC.mul, seq(
        field("left", $._multiplicative_expression),
        field("operator", $.multiplicative_operator),
        field("right", tail("unary_expression")),
      )),
    ),

    multiplicative_operator: _ => choice("*", "/", "mod"),

    ...tier("application_expression", "operand", ($, tail) =>
      prec.left(PREC.application, seq(
        field("function", $._application_expression),
        field("argument", tail("argument")),
      )),
    ),

    application_argument: $ => choice(
      $.prefixed_argument,
      $.application_atom,
    ),

    _argument: $ => $.application_argument,
    _open_argument: $ => alias($._open_application_argument, $.application_argument),
    _open_application_argument: $ => alias($._open_prefixed_argument, $.prefixed_argument),

    // Unlike a leading prefix, an argument prefix takes just one postfix operand.
    prefixed_argument: $ => prefixedArgument($._operand),
    _open_prefixed_argument: $ => prefixedArgument($._open_operand),

    ...tier("unary_expression", "application_expression", ($, tail) =>
      prec(PREC.unary, seq(
        field("operator", choice("~", "not")),
        field("argument", tail("unary_expression")),
      )),
    ),

    _open_operand: $ => choice(
      $.if_expression,
      $.case_expression,
      $.fn_expression,
    ),

    _operand: $ => choice(
      $.let_expression,
      alias($._let_projection, $.field_projection),
      $.application_atom,
    ),

    application_atom: $ => choice(
      $._projection_base,
      $.upper_identifier,
      alias($.qualified_constructor, $.qualified_name),
      $.field_projection,
    ),

    field_projection: $ => prec.left(seq(
      field("receiver", choice($._projection_base, $.field_projection)),
      ".",
      field("label", $.record_label),
    )),

    _let_projection: $ => prec.left(seq(
      field("receiver", choice($.let_expression, alias($._let_projection, $.field_projection))),
      ".",
      field("label", $.record_label),
    )),

    _literal: $ => choice(
      $.integer_literal,
      $.float_literal,
      $.word_literal,
      $.string_literal,
      $.char_literal,
      $.boolean_literal,
    ),

    _projection_base: $ => choice(
      $._literal,
      $.template,
      $.unit_expression,
      $.identifier,
      alias($._qualified_value, $.qualified_name),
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

    record_expression: $ => record($.expression_field),
    expression_field: $ => seq(
      field("label", $.record_label), "=", field("value", $._expression),
    ),

    if_expression: $ => seq(
      "if",
      field("condition", $._expression),
      "then",
      field("consequence", $._expression),
      "else",
      field("alternative", $._expression),
    ),

    let_expression: $ => seq(
      "let",
      repeat($._declaration),
      "in",
      field("body", $._expression),
      "end",
    ),

    case_expression: $ => prec.right(seq(
      "case",
      field("scrutinee", $._expression),
      "of",
      optional("|"),
      choice(
        seq($.case_arm, repeat(seq("|", $.case_arm))),
        seq($.range_arm, "|", $.range_fallback),
      ),
    )),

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

    fn_expression: $ => seq(
      "fn",
      field("parameter", $._pattern),
      "=>",
      field("body", $._expression),
    ),

    tuple_expression: $ => seq(
      "(",
      field("first", $._expression),
      ",",
      field("second", $._expression),
      repeat(seq(",", field("rest", $._expression))),
      ")",
    ),

    list_expression: $ => seq(
      "[",
      optional(seq(
        field("element", $._expression),
        repeat(seq(",", field("element", $._expression))),
      )),
      "]",
    ),

    parenthesized_expression: $ => seq(
      "(",
      $._expression,
      ")",
    ),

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

    _import_package_name: $ => choice(
      $.upper_identifier,
      $.internal_package_identifier,
    ),

    wildcard: _ => "_",

    boolean_literal: _ => choice("true", "false"),

    // Reuse the scanner’s keyword check even where only a name is legal.
    identifier: $ => $._binder,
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
