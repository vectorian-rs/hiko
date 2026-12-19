//! Trusted provider wire contracts. The Hiko wrappers own the public errors.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const AWS_S3_LIST_BUCKETS: &str = "aws_s3_client -> ((string * string Option.option * string Option.option) list, int * string Option.option) Result.result";
pub const AWS_SQS_LIST_QUEUES: &str =
    "aws_sqs_client -> (string list, int * string Option.option) Result.result";
pub const AWS_CLOUDWATCH_DESCRIBE_ALARMS: &str = "aws_cloudwatch_client -> ((string * string * string * string Option.option * string Option.option) list, int * string Option.option) Result.result";
pub const GITHUB_ISSUE_CREATE: &str =
    "string * string * string -> (string, int * int * int) Result.result";
pub const GITHUB_ISSUE_VIEW: &str = "string * int -> (string, int * int * int) Result.result";
pub const GITHUB_ISSUE_UPDATE: &str =
    "string * int * (int * string) list -> (string, int * int * int) Result.result";
pub const GITHUB_ISSUE_LIST: &str = "string -> (string, int * int * int) Result.result";

pub fn signature(name: &str) -> Option<&'static str> {
    Some(match name {
        "aws_s3_list_buckets" => AWS_S3_LIST_BUCKETS,
        "aws_sqs_list_queues" => AWS_SQS_LIST_QUEUES,
        "aws_cloudwatch_describe_alarms" => AWS_CLOUDWATCH_DESCRIBE_ALARMS,
        "github_issue_create" => GITHUB_ISSUE_CREATE,
        "github_issue_view" => GITHUB_ISSUE_VIEW,
        "github_issue_update" => GITHUB_ISSUE_UPDATE,
        "github_issue_list" => GITHUB_ISSUE_LIST,
        _ => return None,
    })
}

pub(super) fn validate(name: &str, value: &SendableValue) -> Result<(), String> {
    let Some(sig) = signature(name) else {
        return Ok(());
    };
    let shape = crate::shape_check::parse_return_type(sig)?;
    crate::shape_check::check_shape(value, &shape.shape)?;
    use SendableValue as S;
    if let S::Data {
        tag: hiko_builtin_meta::RESULT_ERR_TAG,
        fields,
    } = value
    {
        let S::Tuple(parts) = &fields[0] else {
            return Err("invalid provider failure".into());
        };
        let valid = match parts.as_slice() {
            [S::Int(kind @ 0..=3), S::Data { tag, .. }] => {
                name.starts_with("aws_")
                    && (*kind == 2 || *tag == hiko_builtin_meta::OPTION_NONE_TAG)
            }
            [S::Int(kind @ 0..=6), S::Int(detail), S::Int(done)] => {
                name.starts_with("github_")
                    && (*detail == 0 || matches!(kind, 3 | 4))
                    && *done >= 0
                    && (*done == 0 || name == "github_issue_update")
            }
            _ => false,
        };
        if !valid {
            return Err("invalid provider failure".into());
        }
    }
    Ok(())
}

/// Process-local accounting remains observable even when no tree cap is set.
#[derive(Debug)]
pub(crate) struct Usage {
    pub io: Arc<SharedBudget>,
    pub work: Arc<SharedBudget>,
}
impl Default for Usage {
    fn default() -> Self {
        Self {
            io: SharedBudget::new(u64::MAX),
            work: SharedBudget::new(u64::MAX),
        }
    }
}

/// The same tree budgets apply on the pool and inline. Cancellation does not
/// release the native slot: the worker owns that until it actually returns.
#[derive(Clone)]
pub struct JobContext {
    usage: Arc<Usage>,
    cancelled: Arc<AtomicBool>,
    deadline: Option<Instant>,
    work: Option<Arc<SharedBudget>>,
    io: Option<Arc<SharedBudget>>,
    memory: Option<Arc<SharedBudget>>,
}
impl JobContext {
    pub fn new(heap: &Heap, deadline: Option<Instant>) -> Self {
        Self {
            usage: heap.provider_usage.clone(),
            cancelled: Arc::default(),
            deadline,
            work: heap.host_work_budget().cloned(),
            io: heap.io_budget().cloned(),
            memory: heap.memory_budget().cloned(),
        }
    }
    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err("provider cancelled".into());
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err("provider deadline exceeded".into());
        }
        Ok(())
    }
    pub fn work(&self, n: u64) -> Result<(), String> {
        self.check()?;
        if let Some(b) = &self.work {
            b.try_charge(n).map_err(|_| "host work budget exceeded")?;
        }
        self.usage.work.reserve_up_to(n);
        Ok(())
    }
    pub fn output_limit(&self, limit: crate::io_limits::ReadLimit) -> crate::io_limits::ReadLimit {
        crate::io_limits::ReadLimit::new(
            limit.max_bytes,
            limit.limit_name,
            self.io.as_ref().map(|b| b.remaining()),
        )
    }
    pub fn transferred(&self, n: u64) -> Result<(), String> {
        let charged = self.io.as_ref().map_or(n, |b| b.reserve_up_to(n));
        self.usage.io.reserve_up_to(charged);
        if charged < n {
            return Err("max_io_bytes exceeded".into());
        }
        Ok(())
    }
    pub fn reserve(&self, n: u64) -> Result<Reservation, String> {
        self.work(n)?;
        Reservation::new(self.memory.as_ref(), n)
    }
}

pub struct Reservation(Option<Arc<SharedBudget>>, u64);
impl Reservation {
    /// Charge preparation directly on the VM thread, before copying arguments.
    pub fn prepare(heap: &mut Heap, n: u64) -> Result<Self, String> {
        heap.charge_host_work(n)?;
        Self::new(heap.memory_budget(), n)
    }
    fn new(memory: Option<&Arc<SharedBudget>>, n: u64) -> Result<Self, String> {
        if let Some(b) = memory {
            b.try_charge(n)
                .map_err(|_| "provider conversion exceeds memory budget")?;
        }
        Ok(Self(memory.cloned(), n))
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(b) = &self.0 {
            b.refund(self.1)
        }
    }
}

#[cfg(test)]
mod cancellation;

#[cfg(test)]
mod tests {
    use super::*;
    use SendableValue as S;
    #[test]
    fn reject_malformed_nested_outcomes() {
        let name = "aws_s3_list_buckets";
        let row = |date| S::Data {
            tag: 0,
            fields: vec![S::List(vec![S::Tuple(vec![
                S::String("bucket".into()),
                date,
                S::Data {
                    tag: 0,
                    fields: vec![],
                },
            ])])],
        };
        validate(
            name,
            &row(S::Data {
                tag: 1,
                fields: vec![S::String("".into())],
            }),
        )
        .unwrap();
        for bad in [
            S::Data {
                tag: 0,
                fields: vec![S::Int(1)],
            },
            S::Data {
                tag: 2,
                fields: vec![],
            },
            S::Data {
                tag: 1,
                fields: vec![S::Int(1)],
            },
            S::Unit,
        ] {
            assert!(validate(name, &row(bad)).is_err())
        }
        assert!(
            validate(
                name,
                &S::Data {
                    tag: 0,
                    fields: vec![]
                }
            )
            .is_err()
        );
        assert!(
            validate(
                "github_issue_update",
                &S::Data {
                    tag: 1,
                    fields: vec![S::Tuple(vec![S::Int(3), S::Int(1), S::Int(-1)])]
                }
            )
            .is_err()
        );
    }
    #[test]
    fn cancellation_and_shared_limits_are_terminal() {
        let mut heap = Heap::new();
        heap.set_max_io_bytes(5);
        heap.set_max_host_work(10);
        heap.set_max_bytes(8);
        let ctx = JobContext::new(&heap, None);
        let permit = ctx.reserve(7).unwrap();
        assert!(ctx.reserve(2).is_err());
        drop(permit);
        assert!(ctx.work(2).is_err());
        ctx.transferred(4).unwrap();
        assert!(ctx.transferred(2).is_err());
        assert_eq!(heap.io_bytes_used(), 5);
        assert_eq!(heap.host_work_used(), 9);
        ctx.clone().cancel();
        assert!(ctx.check().is_err());
        assert!(
            JobContext::new(&heap, Some(Instant::now()))
                .check()
                .is_err()
        );
    }
}
