//! Operator decisions are append-only and bound to the exact results they reviewed.
use super::{RunError, RunResult, RunStore, model::*, store};
use uuid::Uuid;

/// Historical marks bind to both the machine assessment and the last separate instructor correction.
pub fn finding_basis(
    run_id: Uuid,
    id: Uuid,
    assessments: &[CriterionAssessment],
    corrections: &[HumanCorrection],
) -> RunResult<String> {
    let assessment = assessments
        .iter()
        .find(|assessment| assessment.criterion_id == id)
        .ok_or_else(|| RunError::Invalid("This criterion has not been assessed yet".into()))?;
    let correction = corrections
        .iter()
        .rev()
        .find(|item| item.criterion_id == id);
    Ok(store::hash(&serde_json::to_vec(&(
        run_id, assessment, correction,
    ))?))
}

impl RunSnapshot {
    fn finding_basis(&self, id: Uuid) -> RunResult<String> {
        finding_basis(
            self.inputs.id,
            id,
            &self.checkpoint.assessments,
            &self.corrections,
        )
    }
    fn latest_mark(&self, id: Uuid) -> Option<&ReviewMark> {
        self.operator_review
            .marks
            .iter()
            .rev()
            .find(|mark| mark.criterion_id == id)
    }

    /// Version checked when saving a review, including edits from other windows or processes.
    pub fn criterion_basis(&self, id: Uuid) -> RunResult<String> {
        let basis = self.finding_basis(id)?;
        match self.latest_mark(id).filter(|mark| mark.decision.is_some()) {
            Some(mark) => Ok(store::hash(&serde_json::to_vec(&(basis, mark))?)),
            None => Ok(basis),
        }
    }

    /// The saved instructor decision, or the finding that an instructor would initially see.
    pub fn checkpoint_decision(&self, id: Uuid) -> Option<CheckpointDecision> {
        if let Some(mark) = self.latest_mark(id)
            && let Some(decision) = &mark.decision
            && self
                .finding_basis(id)
                .is_ok_and(|basis| mark.basis == basis)
        {
            return Some(decision.clone());
        }
        // Older runs kept corrections separate from their review marks.
        if let Some(correction) = self
            .corrections
            .iter()
            .rev()
            .find(|item| item.criterion_id == id)
        {
            return Some(CheckpointDecision {
                judgment: correction.judgment,
                comment: correction.reason.clone(),
                timestamp_ms: correction.evidence_ids.iter().find_map(|id| {
                    self.checkpoint
                        .evidence
                        .frame(id)
                        .map(|frame| frame.session_offset_ms)
                }),
            });
        }
        self.checkpoint
            .assessments
            .iter()
            .find(|item| item.criterion_id == id)
            .map(|item| CheckpointDecision {
                judgment: item.judgment,
                comment: String::new(),
                timestamp_ms: None,
            })
    }

    pub fn is_reviewed(&self, id: Uuid) -> bool {
        self.latest_mark(id).is_some_and(|mark| {
            self.finding_basis(id)
                .is_ok_and(|basis| basis == mark.basis)
        })
    }
    /// A complete checkpoint review can stand on its own without a student outcome.
    pub fn all_checkpoints_reviewed(&self) -> bool {
        let criteria = &self.inputs.exercise.checklist.criteria;
        self.checkpoint.stage == super::RunStage::Ready
            && !criteria.is_empty()
            && criteria.iter().all(|c| self.is_reviewed(c.id))
    }

    pub fn assessment_basis(&self) -> RunResult<String> {
        let criteria = self
            .inputs
            .exercise
            .checklist
            .criteria
            .iter()
            .map(|item| self.criterion_basis(item.id))
            .collect::<RunResult<Vec<_>>>()?;
        Ok(store::hash(&serde_json::to_vec(&criteria)?))
    }
    /// Optimistic edit token for both the reviewed checkpoints and the last overall decision.
    /// Saved assessments keep their checkpoint-only basis so older decisions remain readable.
    pub fn assessment_edit_basis(&self) -> RunResult<String> {
        Ok(store::hash(&serde_json::to_vec(&(
            self.assessment_basis()?,
            self.operator_review.assessments.last(),
        ))?))
    }

    pub fn current_student_assessment(&self) -> Option<&StudentAssessment> {
        if self.checkpoint.stage != RunStage::Ready {
            return None;
        }
        let basis = self.assessment_basis().ok()?;
        self.operator_review
            .assessments
            .last()
            .filter(|assessment| assessment.basis == basis)
    }
}
impl RunStore {
    /// Atomically save the judgment, optional evidence moment and review mark for the finding shown.
    pub fn save_checkpoint_review(
        &self,
        id: Uuid,
        criterion_id: Uuid,
        decision: CheckpointDecision,
        expected_basis: &str,
    ) -> RunResult<RunSnapshot> {
        let _lock = self.write_lock(id)?;
        let mut snapshot = self.load(id)?;
        if snapshot.checkpoint.stage != RunStage::Ready
            || snapshot.criterion_basis(criterion_id)? != expected_basis
        {
            return Err(RunError::Invalid(
                "The finding or its review changed. Reload before saving your judgment.".into(),
            ));
        }
        if decision
            .timestamp_ms
            .is_some_and(|ms| ms > snapshot.checkpoint.evidence.duration_ms)
        {
            return Err(RunError::Invalid(
                "The pinned moment is outside the recording.".into(),
            ));
        }
        if snapshot.is_reviewed(criterion_id)
            && snapshot.checkpoint_decision(criterion_id).as_ref() == Some(&decision)
        {
            return Ok(snapshot);
        }
        snapshot.operator_review.marks.push(ReviewMark {
            criterion_id,
            basis: snapshot.finding_basis(criterion_id)?,
            decision: Some(decision),
            created_utc_ms: now()?,
        });
        store::write_json(
            &self.directory(id)?.join("operator-review.json"),
            &snapshot.operator_review,
            true,
        )?;
        Ok(snapshot)
    }

    /// Save an optional overall decision against the reviewed checkpoints and the last saved assessment.
    pub fn save_student_assessment(
        &self,
        id: Uuid,
        outcome: StudentOutcome,
        note: String,
        expected_basis: &str,
    ) -> RunResult<RunSnapshot> {
        let _lock = self.write_lock(id)?;
        let mut snapshot = self.load(id)?;
        if snapshot.assessment_edit_basis()? != expected_basis {
            return Err(RunError::Invalid("The reviewed checkpoints or overall assessment changed. Refresh the history before saving.".into()));
        }
        let basis = snapshot.assessment_basis()?;
        if snapshot.checkpoint.stage != RunStage::Ready
            || !snapshot
                .inputs
                .exercise
                .checklist
                .criteria
                .iter()
                .all(|item| snapshot.is_reviewed(item.id))
        {
            return Err(RunError::Invalid(
                "Finish reviewing every current checkpoint before saving the overall assessment"
                    .into(),
            ));
        }
        if snapshot
            .operator_review
            .assessments
            .last()
            .is_some_and(|last| last.basis == basis && last.outcome == outcome && last.note == note)
        {
            return Ok(snapshot);
        }
        snapshot
            .operator_review
            .assessments
            .push(StudentAssessment {
                outcome,
                note,
                basis,
                created_utc_ms: now()?,
            });
        store::write_json(
            &self.directory(id)?.join("operator-review.json"),
            &snapshot.operator_review,
            true,
        )?;
        Ok(snapshot)
    }
}
pub fn now() -> RunResult<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|time| time.as_millis().try_into().ok())
        .ok_or_else(|| RunError::Invalid("Invalid system clock".into()))
}
