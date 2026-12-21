# JSON and control runtime costs

Part of the [runtime complexity model](complexity.md). Read its sizes, additive terms and
[implementation notes](complexity-notes.md) with every row. Unqualified bounds are baseline
costs; proposal targets are not runtime verification. Includes unchanged source-owned exports.

## Std.Fiber

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`FiberInternal.reverse_into`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L8) (function) | O(n) |
| [`FiberInternal.spawn_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L13) (function) | O(n) + S |
| [`FiberInternal.cancel_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L25) (function) | O(n) + S |
| [`FiberInternal.remove_first`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L35) (function) | O(n) |
| [`FiberInternal.reap_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L40) (function) | O(n) + S |
| [`Fiber.render_error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L58) (function) | O(1) |
| [`Fiber.spawn`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L66) (function) | O(1) + S |
| [`Fiber.join`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L68) (function) | O(1) + S |
| [`Fiber.join_or_fail`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L73) (function) | O(1 + L) + S |
| [`Fiber.cancel`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L78) (function) | O(1) + S |
| [`Fiber.join_all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L83) (function) | O(n) + S |
| [`Fiber.both`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L89) (function) | O(1) + S |
| [`Fiber.all`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L101) (function) | O(n) + S |
| [`Fiber.first`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L114) (function) | O(1) + S |
| [`Fiber.any`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Fiber.hml#L126) (function) | O(n) + S |

## Std.Format

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Format.INT`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L6) (constructor) | O(1) |
| [`Format.BOOL`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L7) (constructor) | O(1) |
| [`Format.STR`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L8) (constructor) | O(1) |
| [`Format.REAL`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L9) (constructor) | O(1) |
| [`Format.bool_to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L11) (function) | O(1) |
| [`Format.item_to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L13) (function) | O(1) |
| [`Format.format_loop`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L21) (function) | O(n² + n·L + a) |
| [`Format.format`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L38) (function) | O(n² + n·L + a) |
| [`Format.spaces`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L40) (function) | O(w²) |
| [`Format.pad_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L42) (function) | O((w + 1)·(n + w)) |
| [`Format.pad_left`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L45) (function) | O((w + 1)·(n + w)) |
| [`Format.clip`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L48) (function) | O(n) |
| [`Format.column`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L53) (function) | O((w + 1)·(n + w)) |
| [`Format.row`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L60) (function) | O(p + L) |
| [`Format.lines`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L62) (function) | O(p + L) |
| [`Format.row_with_widths`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Format.hml#L64) (function) | O(p + Σ (wᵢ + 1)·(nᵢ + wᵢ)) |

## Std.Json

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Json.JNull`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L6) (value) | O(1) access |
| [`Json.JBool`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L7) (value) | O(1) application |
| [`Json.JInt`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L8) (value) | O(1) application |
| [`Json.JFloat`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L9) (value) | O(1) application |
| [`Json.JStr`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L10) (value) | O(1) application |
| [`Json.JArray`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L11) (value) | O(1) application |
| [`Json.JObject`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L12) (value) | O(1) application |
| [`Json.parse`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L15) (function) | O(n + L) + J |
| [`Json.to_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L18) (function) | O(d·(v + L)) |
| [`Json.get`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L20) (function) | B: O(n + L) + J + Q; P: TBD bridge |
| [`Json.keys`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L22) (function) | B: O(n + L) + J + Q; P: TBD bridge |
| [`Json.length`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Json.hml#L24) (function) | B: O(n + L) + J + Q; P: TBD bridge |

## Std.JsonReader

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`JsonReader.of_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L10) (function) | O(n) |
| [`JsonReader.kind`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L11) (function) | O(1 + b + L) + J |
| [`JsonReader.begin_object`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L12) (function) | O(1 + b + L) + J |
| [`JsonReader.begin_array`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L13) (function) | O(1 + b + L) + J |
| [`JsonReader.next_field`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L14) (function) | O(1 + b + L) + J |
| [`JsonReader.find_next_field`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L16) (function) | O(1 + b + q) + J |
| [`JsonReader.next_item`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L17) (function) | O(1 + b + L) + J |
| [`JsonReader.read_null`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L18) (function) | O(1 + b + L) + J |
| [`JsonReader.read_bool`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L19) (function) | O(1 + b + L) + J |
| [`JsonReader.read_string`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L20) (function) | O(1 + b + L) + J |
| [`JsonReader.read_number_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L21) (function) | O(1 + b + L) + J |
| [`JsonReader.read_int`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L22) (function) | O(1 + b + L) + J |
| [`JsonReader.read_word`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L23) (function) | O(1 + b + L) + J |
| [`JsonReader.read_float`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L24) (function) | O(1 + b + L) + J |
| [`JsonReader.skip`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L25) (function) | O(1 + b + L) + J |
| [`JsonReader.finish_object`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L26) (function) | O(1 + b + L) + J |
| [`JsonReader.finish_array`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L27) (function) | O(1 + b + L) + J |
| [`JsonReader.finish`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L28) (function) | O(1 + b + L) + J |
| [`JsonReader.close`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L29) (function) | O(1) |
| [`JsonReader.read_json_text`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/JsonReader.hml#L34) (function) | O(1 + b + L) + J |

## Std.Log

| Export | Runtime cost (B baseline / P proposal) |
|---|---|
| [`Log.Trace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | O(1) |
| [`Log.Debug`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | O(1) |
| [`Log.Info`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | O(1) |
| [`Log.Warn`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | O(1) |
| [`Log.Error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L26) (constructor) | O(1) |
| [`Log.severity`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L28) (function) | O(1) |
| [`Log.level_name`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L36) (function) | O(1) |
| [`Log.enabled`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L45) (function) | O(1) |
| [`Log.parse_level`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L47) (function) | O(n) |
| [`Log.from_env`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L59) (function) | O(n + L) + B + X |
| [`Log.pad_right`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L64) (function) | O((w + 1)·(n + w)) |
| [`Log.two`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L67) (function) | O(1) |
| [`Log.concat`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L69) (function) | O(p + L) |
| [`Log.civil`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L75) (function) | O(1) |
| [`Log.timestamp`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L91) (function) | O(1) |
| [`Log.format_line`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L103) (function) | O(n + L) |
| [`Log.field_parts`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L109) (function) | O(p) |
| [`Log.kv`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L124) (function) | O(p + L) |
| [`Log.now_ms`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L126) (function) | O(1) + X |
| [`Log.Logger`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L130) (constructor) | O(1) |
| [`Log.make`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L133) (function) | O(1) |
| [`Log.log`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L135) (function) | O(1 + L) + X; disabled O(1) |
| [`Log.trace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L140) (function) | O(1 + L) + X; disabled O(1) |
| [`Log.debug`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L142) (function) | O(1 + L) + X; disabled O(1) |
| [`Log.info`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L144) (function) | O(1 + L) + X; disabled O(1) |
| [`Log.warn`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L146) (function) | O(1 + L) + X; disabled O(1) |
| [`Log.error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L148) (function) | O(1 + L) + X; disabled O(1) |
| [`Log.emit`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L154) (function) | O(1) + E |
| [`Log.emit_trace`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L156) (function) | O(1) + E |
| [`Log.emit_debug`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L158) (function) | O(1) + E |
| [`Log.emit_info`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L160) (function) | O(1) + E |
| [`Log.emit_warn`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L162) (function) | O(1) + E |
| [`Log.emit_error`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L164) (function) | O(1) + E |
| [`Log.handle_with`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L167) (function) | O(1) + C + E |
| [`Log.to_stderr`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L182) (function) | O(1) + C + E |
| [`Log.discard`](https://github.com/vectorian-rs/hiko/blob/91fe6b13b94f0788b33da4308f72b55d357ae7a1/libraries/Std-v0.1.0/modules/Log.hml#L184) (function) | O(1) + C + E |
