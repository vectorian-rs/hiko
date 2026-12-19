//! Builtin registration and runtime-bound builtin dispatch.

use super::*;
use crate::extension::{NativeBudgets, TOO_MANY_BUILTINS};
use crate::value::BuiltinFn;

impl VM {
    pub(super) fn register_builtins(&mut self) {
        for (name, func) in crate::builtins::builtin_entries() {
            self.register_core_builtin(name, func);
        }
    }

    /// The value cell of global `slot`, growing the table on first use.
    /// The verifier checked that `slot` is in the program's global table.
    pub(super) fn global_mut(&mut self, slot: usize) -> &mut Option<Value> {
        if self.globals.len() <= slot {
            self.globals
                .resize(self.global_names.len().max(slot + 1), None);
        }
        &mut self.globals[slot]
    }

    /// Register an async extension builtin: `prepare` runs on the VM thread
    /// and returns a job for the I/O pool (see [`crate::extension`]).
    pub fn register_async_builtin(
        &mut self,
        name: impl Into<Arc<str>>,
        prepare: crate::extension::AsyncBuiltinFn,
    ) -> Result<(), String> {
        NativeBudgets::require(self.builtins.native.as_ref())?;
        let name = name.into();
        if hiko_builtin_meta::builtin_result_domain(&name).is_some()
            || hiko_builtin_meta::nested_result_guard(&name)
        {
            return Err("async integer domain results are unsupported".into());
        }
        let idx = u16::try_from(self.builtins.async_fns.len()).map_err(|_| TOO_MANY_BUILTINS)?;
        self.install(name, async_builtin_placeholder, BuiltinKind::Async(idx))?;
        Arc::make_mut(&mut self.builtins).async_fns.push(prepare);
        Ok(())
    }

    /// Register a raw Rust callback. Its name cannot opt it into core dispatch.
    pub fn register_builtin(
        &mut self,
        name: impl Into<Arc<str>>,
        func: BuiltinFn,
    ) -> Result<(), String> {
        NativeBudgets::require(self.builtins.native.as_ref())?;
        let name = name.into();
        if crate::extension::provider::signature(&name).is_some() {
            return Err(format!("{name} requires checked async dispatch"));
        }
        let domain = hiko_builtin_meta::builtin_result_domain(&name);
        self.install(name, func, BuiltinKind::Native(domain))
    }

    pub(crate) fn register_core_builtin(&mut self, name: &'static str, func: BuiltinFn) {
        self.install(name.into(), func, BuiltinKind::of(name))
            .expect("reserved core builtin slot");
    }

    fn install(
        &mut self,
        name: Arc<str>,
        func: BuiltinFn,
        kind: BuiltinKind,
    ) -> Result<(), String> {
        let idx = u16::try_from(self.builtins.entries.len()).map_err(|_| TOO_MANY_BUILTINS)?;
        let table = Arc::make_mut(&mut self.builtins);
        table.entries.push(BuiltinEntry {
            name: name.clone(),
            func,
        });
        table.values.push(Value::Builtin(idx));
        table.kinds.push(kind);
        table.by_name.insert(name.clone(), idx);
        // A global already resolved to an earlier builtin of this name now
        // refers to the new one.
        if let Some(slot) = self.global_names.iter().position(|g| *g == name)
            && let Some(Some(global @ Value::Builtin(_))) = self.globals.get_mut(slot)
        {
            *global = Value::Builtin(idx);
        }
        Ok(())
    }

    /// Register a builtin with an owned name string.
    pub fn register_builtin_owned(&mut self, name: String, func: BuiltinFn) -> Result<(), String> {
        self.register_builtin(name, func)
    }

    /// Common path for builtins that suspend the current process and hand
    /// control back to the runtime.
    pub(super) fn suspend_for_runtime_request(
        &mut self,
        request: RuntimeRequest,
        callee_pos: usize,
    ) -> Result<(), RuntimeError> {
        self.pending_runtime_request = Some(request);
        self.stack.truncate(callee_pos);
        self.push(Value::Unit)?;
        Err(RuntimeError {
            message: "runtime request".into(),
        })
    }

    pub(super) fn call_builtin(
        &mut self,
        builtin_id: u16,
        callee_pos: usize,
        arity: usize,
    ) -> Result<(), RuntimeError> {
        // Every builtin takes one (possibly tuple) argument; the compiler
        // always emits `Call 1`, but bytecode may use another arity.
        if arity != 1 {
            return Err(RuntimeError {
                message: format!("builtin expects 1 arg, got {arity}"),
            });
        }
        let kind = self.builtins.kinds[builtin_id as usize];
        // Plain calls need neither native admission nor a result guard.
        if kind != BuiltinKind::Plain {
            return self.call_special_builtin(kind, builtin_id, callee_pos);
        }
        let result = self.invoke_builtin(builtin_id, callee_pos)?;
        self.stack.truncate(callee_pos);
        self.push(result)
    }

    fn invoke_builtin(
        &mut self,
        builtin_id: u16,
        callee_pos: usize,
    ) -> Result<Value, RuntimeError> {
        let func = self.builtins.entries[builtin_id as usize].func;
        let args = &self.stack[callee_pos + 1..callee_pos + 2];
        func(args, &mut self.heap).map_err(|message| RuntimeError { message })
    }

    fn call_guarded_builtin(
        &mut self,
        builtin_id: u16,
        callee_pos: usize,
        domain: Option<hiko_builtin_meta::IntegerDomain>,
    ) -> Result<(), RuntimeError> {
        let result = self.invoke_builtin(builtin_id, callee_pos)?;
        let name = &self.builtins.entries[builtin_id as usize].name;
        if hiko_builtin_meta::nested_result_guard(name) {
            static SHAPES: std::sync::LazyLock<
                std::collections::HashMap<&'static str, crate::shape_check::ReturnType>,
            > = std::sync::LazyLock::new(|| {
                hiko_builtin_meta::builtin_type_signatures()
                    .filter(|(name, _)| hiko_builtin_meta::nested_result_guard(name))
                    .map(|(name, sig)| {
                        (
                            name,
                            crate::shape_check::parse_return_type(sig.ty)
                                .expect("validated core signature"),
                        )
                    })
                    .collect()
            });
            let ty = SHAPES.get(name.as_ref()).ok_or_else(|| RuntimeError {
                message: format!("{name}: unavailable result schema"),
            })?;
            crate::shape_check::check_value_shape(result, &self.heap, &ty.shape).map_err(
                |message| RuntimeError {
                    message: format!("{name}: {message}"),
                },
            )?;
        }
        if let Some(domain) = domain
            && !matches!(result, Value::Int(n) if domain.contains(n))
        {
            return Err(RuntimeError {
                message: format!("{name} returned an invalid {domain:?}"),
            });
        }
        self.stack.truncate(callee_pos);
        self.push(result)
    }

    fn call_special_builtin(
        &mut self,
        kind: BuiltinKind,
        builtin_id: u16,
        callee_pos: usize,
    ) -> Result<(), RuntimeError> {
        match kind {
            BuiltinKind::Native(domain) => {
                let _slot = self.admit_native()?;
                return self.call_guarded_builtin(builtin_id, callee_pos, domain);
            }
            BuiltinKind::Composite => {
                return self.call_guarded_builtin(builtin_id, callee_pos, None);
            }
            BuiltinKind::Checked(domain) => {
                return self.call_guarded_builtin(builtin_id, callee_pos, Some(domain));
            }
            _ => {}
        }
        #[cfg(feature = "builtin-json-reader")]
        if let BuiltinKind::JsonReader(op) = kind {
            let arg = self.stack[callee_pos + 1];
            let result = self.call_json_reader(op, arg)?;
            self.stack.truncate(callee_pos);
            return self.push(result);
        }
        if let BuiltinKind::Async(idx) = kind {
            return self.call_async_builtin(builtin_id, idx, callee_pos);
        }
        let first_arg = self.stack[callee_pos + 1];

        if kind == BuiltinKind::Spawn {
            let closure_val = self.stack[callee_pos + 1];
            match closure_val {
                Value::Heap(r) => match self.heap.get(r) {
                    Ok(HeapObject::Closure {
                        proto_idx,
                        captures,
                    }) => {
                        let proto_idx = *proto_idx;
                        let captures = captures.clone();
                        self.refresh_spawn_snapshot()?;
                        let mut serialized = Vec::new();
                        for &v in captures.iter() {
                            self.heap
                                .charge_host_work(crate::sendable::SENDABLE_BOUNDARY_BASE_HOST_WORK)
                                .map_err(|e| RuntimeError {
                                    message: format!("spawn: {e}"),
                                })?;
                            // A value already sent to an earlier child is
                            // reused, and its serialization is not charged again.
                            let (sendable, fresh) =
                                crate::sendable::serialize_shared(v, &mut self.heap).map_err(
                                    |e| RuntimeError {
                                        message: format!("spawn: {e}"),
                                    },
                                )?;
                            if fresh {
                                self.heap
                                    .charge_host_work(crate::sendable::host_work_for_sendable(
                                        &sendable,
                                    ))
                                    .map_err(|e| RuntimeError {
                                        message: format!("spawn: {e}"),
                                    })?;
                            }
                            serialized.push(sendable);
                        }
                        return self.suspend_for_runtime_request(
                            RuntimeRequest::Spawn {
                                proto_idx,
                                captures: serialized,
                            },
                            callee_pos,
                        );
                    }
                    _ => {
                        return Err(RuntimeError {
                            message: "spawn: expected a function".into(),
                        });
                    }
                },
                _ => {
                    return Err(RuntimeError {
                        message: "spawn: expected a function".into(),
                    });
                }
            }
        }

        if kind == BuiltinKind::Await {
            let pid_val = self.stack[callee_pos + 1];
            match pid_val {
                Value::Pid(pid) => {
                    return self
                        .suspend_for_runtime_request(RuntimeRequest::Await(pid), callee_pos);
                }
                _ => {
                    return Err(RuntimeError {
                        message: "await_process: expected Pid".into(),
                    });
                }
            }
        }

        if kind == BuiltinKind::AwaitResult {
            let pid_val = self.stack[callee_pos + 1];
            match pid_val {
                Value::Pid(pid) => {
                    return self
                        .suspend_for_runtime_request(RuntimeRequest::AwaitResult(pid), callee_pos);
                }
                _ => {
                    return Err(RuntimeError {
                        message: "await_process_result: expected Pid".into(),
                    });
                }
            }
        }

        if kind == BuiltinKind::Cancel {
            let pid_val = self.stack[callee_pos + 1];
            match pid_val {
                Value::Pid(pid) => {
                    return self
                        .suspend_for_runtime_request(RuntimeRequest::Cancel(pid), callee_pos);
                }
                _ => {
                    return Err(RuntimeError {
                        message: "cancel: expected Pid".into(),
                    });
                }
            }
        }

        if kind == BuiltinKind::AwaitAll {
            let list = self.stack[callee_pos + 1];
            let admission = crate::runtime_ops::GroupAdmission::read(self, list)
                .map_err(|message| RuntimeError { message })?;
            return self
                .suspend_for_runtime_request(RuntimeRequest::AwaitAll(admission), callee_pos);
        }

        if kind == BuiltinKind::WaitAny {
            let pids = crate::builtins::extract_pid_list_arg(
                &self.stack[callee_pos + 1..callee_pos + 2],
                &self.heap,
                "wait_any",
            )
            .map_err(|message| RuntimeError { message })?;
            return self.suspend_for_runtime_request(RuntimeRequest::WaitAny(pids), callee_pos);
        }

        #[cfg(feature = "builtin-http")]
        if self.async_io
            && let Some(format) = http_format(kind)
        {
            let args = &self.stack[callee_pos + 1..callee_pos + 2];
            let name = self.builtins.entries[builtin_id as usize].name.as_ref();
            match crate::builtins::prepare(args, &mut self.heap, name, format)
                .map_err(|message| RuntimeError { message })?
            {
                Ok(request) => {
                    return self
                        .suspend_for_runtime_request(RuntimeRequest::Io(request), callee_pos);
                }
                Err(error) => {
                    let value = crate::outcome::alloc(&mut self.heap, Err(error))
                        .map_err(|message| RuntimeError { message })?;
                    self.stack.truncate(callee_pos);
                    return self.push(value);
                }
            }
        }
        if self.async_io {
            let io_request = if kind == BuiltinKind::Sleep {
                match self.stack[callee_pos + 1] {
                    Value::Int(ms) if ms >= 0 => Some(crate::io_backend::IoRequest::Sleep(
                        std::time::Duration::from_millis(ms as u64),
                    )),
                    // Invalid arguments go through the same direct classifier.
                    _ => None,
                }
            } else if kind == BuiltinKind::ReadFile {
                let path = crate::builtins::extract_string_arg(
                    &self.stack[callee_pos + 1..callee_pos + 2],
                    &self.heap,
                    "read_file",
                )
                .map_err(|msg| RuntimeError { message: msg })?;
                #[cfg(feature = "builtin-filesystem")]
                {
                    if self.heap.has_cap_fs_policy() {
                        let candidates =
                            self.heap
                                .cap_candidates_for("read_file", &path)
                                .map_err(|e| RuntimeError {
                                    message: format!("read_file: {e}"),
                                })?;
                        Some(crate::io_backend::IoRequest::CapReadFile {
                            candidates,
                            preopen_error: self.heap.preopen_error("read_file"),
                            path: path.to_string(),
                            max_bytes: self.heap.file_read_limit(),
                        })
                    } else {
                        Some(crate::io_backend::IoRequest::ReadFile {
                            path: path.to_string(),
                            max_bytes: self.heap.file_read_limit(),
                        })
                    }
                }
                #[cfg(not(feature = "builtin-filesystem"))]
                {
                    let _ = path;
                    None
                }
            } else {
                None
            };
            if let Some(request) = io_request {
                return self.suspend_for_runtime_request(RuntimeRequest::Io(request), callee_pos);
            }
        }

        if kind == BuiltinKind::Exec {
            let exec_arg = self.stack[callee_pos + 1];
            let prepared = match self.prepare_exec_job(exec_arg)? {
                Ok(job) => job,
                Err(error) => {
                    let value = crate::outcome::alloc(&mut self.heap, Err(error))
                        .map_err(|message| RuntimeError { message })?;
                    self.stack.truncate(callee_pos);
                    return self.push(value);
                }
            };
            if self.async_io {
                return self.suspend_for_runtime_request(
                    RuntimeRequest::Io(crate::io_backend::IoRequest::Exec(prepared)),
                    callee_pos,
                );
            }
            let (value, bytes) = prepared.run().map_err(|message| {
                let _ = self.heap.charge_transferred_bytes(prepared.output_bytes());
                RuntimeError { message }
            })?;
            self.heap
                .charge_transferred_bytes(bytes)
                .map_err(|e| RuntimeError {
                    message: format!("exec: {e}"),
                })?;
            let result =
                crate::sendable::deserialize(&value, &mut self.heap).map_err(|e| RuntimeError {
                    message: e.to_string(),
                })?;
            self.stack.truncate(callee_pos);
            self.push(result)?;
            return Ok(());
        }

        let result = self.invoke_builtin(builtin_id, callee_pos)?;
        self.stack.truncate(callee_pos);
        let (newline, to_stderr) = match kind {
            BuiltinKind::Print => (false, false),
            BuiltinKind::Println => (true, false),
            BuiltinKind::Eprint => (false, true),
            BuiltinKind::Eprintln => (true, true),
            _ => return self.push(result),
        };
        let mut displayed = self.display_value(&first_arg);
        if newline {
            displayed.push('\n');
        }
        let stream = if to_stderr { "stderr" } else { "stdout" };
        let write_error = |e: &dyn std::fmt::Display| RuntimeError {
            message: format!("{stream}: {e}"),
        };
        self.heap
            .charge_io_bytes(displayed.len() as u64)
            .map_err(|e| write_error(&e))?;
        let sink = if to_stderr {
            &self.error_sink
        } else {
            &self.output_sink
        };
        let result = match sink.as_ref().map(|sink| sink.write_counted(&displayed)) {
            Some(Err((written, error))) => {
                let remaining = displayed
                    .len()
                    .checked_sub(written)
                    .ok_or_else(|| write_error(&"invalid output byte count"))?;
                self.heap.release_unwritten(remaining as u64);
                // Capture is text-only; do not fabricate a replacement scalar
                // for a write interrupted within a UTF-8 sequence.
                displayed.truncate(displayed.floor_char_boundary(written));
                Err(error)
            }
            _ => Ok(Value::Unit),
        };
        if !to_stderr
            && let Some(output) = &mut self.output
            && (result.is_ok() || !displayed.is_empty())
        {
            output.push(displayed);
        }
        // Even a terminal sink failure may have emitted a prefix.
        let result = match result {
            Ok(value) => Ok(value),
            Err(error) => {
                if !sink
                    .as_ref()
                    .is_some_and(|s| s.is_operational_error(&error))
                {
                    return Err(write_error(&error));
                }
                let cause = hiko_builtin_meta::StdioIoKind::operational(error.kind())
                    .ok_or_else(|| write_error(&error))?;
                Err(hiko_builtin_meta::StdioError::Io(cause))
            }
        };
        let result = crate::outcome::alloc(&mut self.heap, result)
            .map_err(|message| RuntimeError { message })?;
        self.push(result)
    }
}

impl VM {
    fn admit_native(&mut self) -> Result<crate::budget::BudgetSlot, RuntimeError> {
        NativeBudgets::require(self.builtins.native.as_ref())
            .and_then(|budgets| budgets.admit(&mut self.heap))
            .map_err(|message| RuntimeError { message })
    }

    /// Prepare an async extension builtin's job. Under the threaded runtime
    /// the job runs on the I/O pool and the process suspends; otherwise it
    /// runs here, and its result is charged as I/O the same way.
    fn call_async_builtin(
        &mut self,
        builtin_id: u16,
        idx: u16,
        callee_pos: usize,
    ) -> Result<(), RuntimeError> {
        let slot = self.admit_native()?;
        let prepare = self.builtins.async_fns[idx as usize];
        let name = self.builtins.entries[builtin_id as usize].name.clone();
        let args = &self.stack[callee_pos + 1..callee_pos + 2];
        let deadline = if crate::extension::provider::signature(&name).is_some() {
            let limits = self.heap.io_limits();
            let timeout = if name.starts_with("github_") {
                limits.exec_timeout
            } else {
                limits.http_timeout
            };
            Some(
                std::time::Instant::now()
                    .checked_add(timeout)
                    .ok_or_else(|| RuntimeError {
                        message: "provider deadline overflow".into(),
                    })?,
            )
        } else {
            None
        };
        let context = crate::extension::provider::JobContext::new(&self.heap, deadline);
        let job = prepare(args, &mut self.heap).map_err(|message| RuntimeError { message })?;
        let job = crate::extension::ExtensionJob::new(name, job, slot, context);
        if self.async_io {
            return self.suspend_for_runtime_request(
                RuntimeRequest::Io(crate::io_backend::IoRequest::Extension(job)),
                callee_pos,
            );
        }
        let sendable = job.run().map_err(|message| RuntimeError { message })?;
        let rt = |e: String| RuntimeError { message: e };
        self.heap
            .charge_io_bytes(job.estimated_io(&sendable))
            .map_err(|e| rt(e.to_string()))?;
        let value = crate::sendable::deserialize(&sendable, &mut self.heap)
            .map_err(|e| rt(e.to_string()))?;
        self.stack.truncate(callee_pos);
        self.push(value)
    }
}

/// Stands in for an async builtin's function; `call_builtin` dispatches on
/// the kind and never calls it.
fn async_builtin_placeholder(_: &[Value], _: &mut crate::heap::Heap) -> Result<Value, String> {
    Err("async builtin called without the VM's dispatcher".into())
}

/// The response format of an HTTP builtin kind.
#[cfg(feature = "builtin-http")]
fn http_format(kind: BuiltinKind) -> Option<crate::io_backend::HttpResponseFormat> {
    use crate::io_backend::HttpResponseFormat;
    match kind {
        BuiltinKind::HttpGet | BuiltinKind::Http(HttpFormat::Text) => {
            Some(HttpResponseFormat::Text)
        }
        BuiltinKind::Http(HttpFormat::Json) => Some(HttpResponseFormat::Json),
        BuiltinKind::Http(HttpFormat::Msgpack) => Some(HttpResponseFormat::Msgpack),
        BuiltinKind::Http(HttpFormat::Bytes) => Some(HttpResponseFormat::Bytes),
        _ => None,
    }
}
