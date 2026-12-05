//! Live [`GuideInspectPort`] implementation backed by `iptv_runtime`.

use std::rc::Rc;
use std::time::Duration;

use iptv_import::CancelToken;
use iptv_library::{SourceId, inspection::*};
use iptv_runtime::Runtime;
use iptv_runtime::model::{InspectionControl, ProbeRequest, ProbeTarget};

use crate::stores::guide_inspect::{GuideInspectPort, InspectProbeTarget};
use crate::stores::ports::BoxFuture;

pub(crate) struct LiveGuideInspectPort {
    runtime: Rc<Runtime>,
}

impl LiveGuideInspectPort {
    pub(crate) fn new(runtime: Rc<Runtime>) -> Self {
        Self { runtime }
    }

    fn control(cancel: CancelToken) -> InspectionControl {
        InspectionControl {
            cancel,
            timeout: Duration::from_secs(60),
        }
    }
}

impl GuideInspectPort for LiveGuideInspectPort {
    fn has_workers(&self) -> bool {
        crate::host::HAS_WORKERS
    }

    fn now_unix(&self) -> i64 {
        crate::time::wall_unix()
    }

    fn local_offset_minutes(&self, unix: i64) -> i32 {
        crate::host::offset_minutes(unix)
    }

    fn epg_audit(
        &self,
        query: Query,
        window: TimeWindow,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Coverage>>> {
        let rt = Rc::clone(&self.runtime);
        let control = Self::control(cancel);
        Box::pin(async move { rt.epg_audit(query, window, control).await })
    }

    fn epg_candidates(
        &self,
        subject: ChannelRef,
        query: Query,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Candidate>>> {
        let rt = Rc::clone(&self.runtime);
        let control = Self::control(cancel);
        Box::pin(async move { rt.epg_candidates(subject, query, control).await })
    }

    fn query_programs(
        &self,
        query: Query,
        window: TimeWindow,
        subject: Option<ChannelRef>,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<ProgramInfo>>> {
        let rt = Rc::clone(&self.runtime);
        let control = Self::control(cancel);
        Box::pin(async move { rt.query_programs(query, window, subject, control).await })
    }

    fn probe_feed(
        &self,
        source: SourceId,
        target: InspectProbeTarget,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<ProbeSummary>> {
        let rt = Rc::clone(&self.runtime);
        let control = Self::control(cancel);
        let target = match target {
            InspectProbeTarget::Configured(feed) => ProbeTarget::Configured(feed),
            InspectProbeTarget::Supplied(link) => {
                ProbeTarget::Supplied(iptv_providers::SecretUrl::new(link))
            }
        };
        Box::pin(async move {
            rt.probe_feed(ProbeRequest { source, target }, control)
                .await
        })
    }

    fn probe_candidates(
        &self,
        evidence: ProbeEvidence,
        query: String,
        after: Option<Cursor>,
        limit: u32,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Candidate>>> {
        let rt = Rc::clone(&self.runtime);
        let control = Self::control(cancel);
        Box::pin(async move {
            rt.probe_candidates(evidence, query, after, limit, control)
                .await
        })
    }

    fn probe_schedule(
        &self,
        evidence: ProbeEvidence,
        candidate: CandidateRef,
        window: TimeWindow,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Vec<CandidateProgram>>> {
        let rt = Rc::clone(&self.runtime);
        let control = Self::control(cancel);
        Box::pin(async move {
            rt.probe_schedule(evidence, candidate, window, control)
                .await
        })
    }
}
