//! Retain verified manifests only. Preflight holds at most two decoded pairs
//! and finishes every cross-stage check before creating the output directory.
use super::{archive, isolated, separate, Pair, Plan, Result, Snapshot, Source, Stage};
use std::path::{Path, PathBuf};

pub(super) struct Capture {
    path: PathBuf,
    pub(super) meta: archive::Manifest,
}

impl Capture {
    fn remember(path: PathBuf, pair: Pair) -> Self {
        Self {
            path,
            meta: pair.meta,
        }
    }

    // Re-validate the audio itself *and* pin the original identity in case a
    // valid, self-consistent replacement was written between stages.
    pub(super) fn load(&self) -> Result<Pair> {
        let pair = archive::load(&self.path)?;
        if pair.meta.sha256 != self.meta.sha256 || pair.meta.origin != self.meta.origin {
            return Err(format!("Capture changed after preflight: {}", self.path.display()).into());
        }
        Ok(pair)
    }

    fn independent<'a>(&self, others: impl Iterator<Item = &'a Self>) -> Result<()> {
        let pair = self.load()?;
        for other in others {
            separate(&pair, &other.load()?)?;
        }
        Ok(())
    }
}

pub(super) struct Job<'a> {
    pub(super) stage: Stage,
    pub(super) source: &'a Source,
    pub(super) fit: Capture,
    pub(super) check: Capture,
}

pub(super) struct Captures<'a> {
    pub(super) chain: Capture,
    pub(super) picks: Option<Capture>,
    pub(super) serial: Option<Capture>,
    pub(super) serial_fit: Option<Capture>,
    pub(super) jobs: Vec<Job<'a>>,
}

impl Captures<'_> {
    // Pin roles, not paths. A session can move without silently switching
    // either the training material or its independent test performances.
    pub(super) fn snapshot(&self) -> Snapshot {
        let mut files = Snapshot::from([("chain".into(), self.chain.meta.clone())]);
        if let Some(extra) = &self.picks {
            files.insert("picking".into(), extra.meta.clone());
        }
        if let Some(extra) = &self.serial {
            files.insert("serial".into(), extra.meta.clone());
        }
        if let Some(extra) = &self.serial_fit {
            files.insert("serial_fit".into(), extra.meta.clone());
        }
        for job in &self.jobs {
            let stage = job.stage.name();
            files.insert(format!("{stage}/fit"), job.fit.meta.clone());
            files.insert(format!("{stage}/check"), job.check.meta.clone());
        }
        files
    }
}

pub(super) fn scan<'a>(
    base: &Path,
    plan: &Plan,
    items: Vec<(Stage, &'a Source)>,
) -> Result<Captures<'a>> {
    let path = base.join(&plan.chain_check);
    let chain = archive::load(&path)?;
    if plan
        .offset_frames
        .is_some_and(|k| k.unsigned_abs() > chain.meta.rate as usize / 2)
    {
        return Err("Invalid full-chain timing anchor".into());
    }
    let picks = if let Some(file) = &plan.picking_check {
        let path = base.join(file);
        let extra = archive::load(&path)?;
        separate(&chain, &extra)?;
        if extra.meta.origin != chain.meta.origin {
            return Err("Use the same source type for both full-chain checks".into());
        }
        Some(Capture::remember(path, extra))
    } else {
        None
    };
    let stage_capture = |file: &Path, delay: Option<isize>| -> Result<Capture> {
        let path = base.join(file);
        // The reamp recorder already trimmed transport on both returns.
        // Even automatic alignment would remove some of the model response.
        if delay != Some(0) && path.join("../capture.json").try_exists()? {
            return Err(format!(
                "Use delay_frames = 0 for an already aligned reamp capture: {}",
                path.display()
            )
            .into());
        }
        let pair = archive::load(&path)?;
        isolated(&pair, &chain)?;
        Ok(Capture::remember(path, pair))
    };
    let mut jobs = Vec::<Job>::new();
    for (stage, source) in items {
        let fit = stage_capture(&source.fit, source.delay_frames)?;
        let check = stage_capture(&source.check, source.delay_frames)?;
        if jobs.iter().any(|prior| {
            fit.meta.sha256 == prior.fit.meta.sha256 || check.meta.sha256 == prior.check.meta.sha256
        }) {
            return Err("Each module needs its own isolated captures".into());
        }
        jobs.push(Job {
            stage,
            source,
            fit,
            check,
        });
    }
    let serial_fit = if let Some(file) = &plan.serial_fit {
        if plan.serial_check.is_none()
            || jobs.len() != 3
            || jobs.iter().any(|job| job.source.delay_frames != Some(0))
        {
            return Err(
                "A serial fit requires a serial check and all three modules with delay_frames = 0"
                    .into(),
            );
        }
        let fit = stage_capture(file, Some(0))?;
        if fit.meta.frames != jobs[1].fit.meta.frames {
            return Err("Serial and amp training probes must be the same length".into());
        }
        Some(fit)
    } else {
        None
    };
    let serial = if let Some(file) = &plan.serial_check {
        if jobs.len() != 3 {
            return Err("A serial check requires all three modules".into());
        }
        Some(stage_capture(file, Some(0))?)
    } else {
        None
    };
    let chain = Capture::remember(path, chain);
    if let Some(serial) = &serial {
        serial.independent(
            jobs.iter()
                .flat_map(|job| [&job.fit, &job.check])
                .chain(picks.iter())
                .chain(serial_fit.iter()),
        )?;
    }
    if let Some(fit) = &serial_fit {
        fit.independent(jobs.iter().map(|job| &job.check).chain(picks.iter()))?;
        // A shared training DI is valid, but the serial response must
        // actually come from a separate pass through the assembled rig.
        let target = fit.load()?.target;
        for job in &jobs {
            if job.fit.load()?.target == target {
                return Err("A serial fit requires its own return".into());
            }
        }
    }
    // Stages may share a fit probe or a check probe, never one across roles.
    for job in &jobs {
        job.fit.independent(jobs.iter().map(|other| &other.check))?;
    }
    if let Some(extra) = &picks {
        extra.independent(jobs.iter().flat_map(|job| [&job.fit, &job.check]))?;
    }
    let captures = Captures {
        chain,
        picks,
        serial,
        serial_fit,
        jobs,
    };
    if plan
        .captures
        .as_ref()
        .is_some_and(|files| *files != captures.snapshot())
    {
        return Err(
            "A recording changed since this plan was created. Check the original captures".into(),
        );
    }
    Ok(captures)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        excite::stimulus,
        train::modules::{run, validate_plan},
    };
    use archive::Origin;
    use rifflumen::preset;
    use serde_json::json;
    use std::fs;

    fn plan() -> serde_json::Value {
        json!({
            "original":"strike", "chain_check":"chain", "picking_check":"picks",
            "drive":{"slot":3, "fit":"fit", "check":"check"},
            "amp":{"slot":4, "fit":"fit2", "check":"check2"}
        })
    }

    fn fixture(base: &Path) -> Result<()> {
        // Reusing an identical probe across two fits or two checks is OK.
        for (name, seed, response) in [
            ("chain", 11, 21),
            ("picks", 12, 22),
            ("fit", 13, 23),
            ("check", 14, 24),
            ("fit2", 13, 25),
            ("check2", 14, 26),
        ] {
            archive::save(
                &base.join(name),
                Origin::Synthetic,
                48000,
                &stimulus(seed, 2, 0),
                &stimulus(response, 2, 0),
            )?;
        }
        Ok(())
    }

    #[test]
    fn serial_fit_is_pinned_and_requires_a_separate_aligned_check() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        fixture(base)?;
        for (name, dry, wet) in [
            ("cab_fit", 13, 27),
            ("cab_check", 14, 28),
            ("stack_fit", 13, 29),
            ("stack_check", 15, 30),
            ("shared_return", 16, 25),
            ("shared_check", 17, 28),
        ] {
            archive::save(
                &base.join(name),
                Origin::Synthetic,
                48000,
                &stimulus(dry, 2, 0),
                &stimulus(wet, 2, 0),
            )?;
        }
        let mut data = plan();
        data["serial_fit"] = "stack_fit".into();
        data["serial_check"] = "stack_check".into();
        data["drive"]["delay_frames"] = 0.into();
        data["amp"]["delay_frames"] = 0.into();
        let validate = |p: &serde_json::Value| validate_plan(base, p.to_string().as_bytes());
        assert!(validate(&data).is_err());
        data["cab"] = json!({"slot":5, "fit":"cab_fit", "check":"cab_check","delay_frames":0});
        let snapshot = validate(&data)?;
        assert_eq!(
            snapshot["serial_fit"],
            archive::load(&base.join("stack_fit"))?.meta
        );
        for key in ["drive", "amp", "cab"] {
            let mut invalid = data.clone();
            invalid[key]["delay_frames"] = 1.into();
            assert!(validate(&invalid).is_err());
        }
        let mut missing = data.clone();
        missing["serial_check"] = json!(null);
        assert!(validate(&missing).is_err());
        for file in [
            "chain",
            "picks",
            "stack_check",
            "check",
            "shared_return",
            "shared_check",
        ] {
            let mut invalid = data.clone();
            invalid["serial_fit"] = file.into();
            assert!(validate(&invalid).is_err(), "accepted {file}");
        }
        data["captures"] = serde_json::to_value(snapshot)?;
        validate(&data)?;
        data["serial_fit"] = json!(null);
        assert!(validate(&data).is_err());
        Ok(())
    }

    #[test]
    fn rejects_swapped_audio_and_origin_even_with_valid_manifests() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        fixture(base)?;
        let plan: Plan = serde_json::from_value(plan())?;
        let captures = scan(base, &plan, plan.stages(&preset::factory(4))?)?;
        let fit = &captures.jobs[1].fit;
        fit.load()?;
        fs::rename(&fit.path, base.join("old-fit"))?;
        fs::rename(base.join("fit"), &fit.path)?;
        assert!(matches!(fit.load(), Err(e) if e.to_string().contains("changed after preflight")));

        let picks = captures.picks.unwrap();
        let pair = picks.load()?;
        fs::rename(&picks.path, base.join("old-picks"))?;
        archive::save(
            &picks.path,
            Origin::Imported,
            48000,
            &pair.dry,
            &pair.target,
        )?;
        assert!(
            matches!(picks.load(), Err(e) if e.to_string().contains("changed after preflight"))
        );
        Ok(())
    }

    #[test]
    fn cross_stage_leaks_fail_before_output_or_training() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        fixture(base)?;
        let mut inverted = stimulus(13, 2, 0);
        inverted.iter_mut().flatten().for_each(|x| *x *= -0.37);
        // Only the first fit and the second check share a performance.
        fs::rename(base.join("fit2"), base.join("old-fit"))?;
        fs::rename(base.join("check2"), base.join("old-check"))?;
        archive::save(
            &base.join("fit2"),
            Origin::Synthetic,
            48000,
            &stimulus(15, 2, 0),
            &stimulus(25, 2, 0),
        )?;
        archive::save(
            &base.join("check2"),
            Origin::Synthetic,
            48000,
            &inverted,
            &stimulus(26, 2, 0),
        )?;
        let source = base.join("plan.json");
        fs::write(&source, plan().to_string())?;
        let dest = base.join("out");
        let err = run(&[
            source.display().to_string(),
            dest.display().to_string(),
            "--reuse".into(),
            base.display().to_string(),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("independent validation"));
        assert!(!dest.exists());
        Ok(())
    }

    #[test]
    fn picking_check_cannot_share_an_isolated_return() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        fixture(base)?;
        let mut data = plan();
        data["picking_check"] = "shared".into();
        // Different DI, identical return to the second stage check.
        archive::save(
            &base.join("shared"),
            Origin::Synthetic,
            48000,
            &stimulus(15, 2, 0),
            &stimulus(26, 2, 0),
        )?;
        let err = validate_plan(base, data.to_string().as_bytes()).unwrap_err();
        assert!(err.to_string().contains("independent validation"));
        Ok(())
    }

    #[test]
    fn trimmed_fit_or_check_requires_explicit_zero_delay() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        fixture(base)?;
        let trimmed = base.join("trimmed");
        archive::create_dir(&trimmed)?;
        fs::write(trimmed.join("capture.json"), "{}")?;
        let mut data = plan();
        for role in ["check", "fit"] {
            fs::rename(base.join(role), trimmed.join(role))?;
            data["drive"][role] = format!("trimmed/{role}").into();
            let validate =
                |data: &serde_json::Value| validate_plan(base, data.to_string().as_bytes());
            for invalid in [json!(null), json!(73), json!(-73)] {
                data["drive"]["delay_frames"] = invalid;
                let err = validate(&data).unwrap_err();
                assert!(err.to_string().contains("delay_frames = 0"));
            }
            data["drive"]["delay_frames"] = 0.into();
            validate(&data)?;
            fs::rename(trimmed.join(role), base.join(role))?;
            data["drive"][role] = role.into();
        }
        Ok(())
    }
}
