// SPDX-License-Identifier: AGPL-3.0-or-later

//! BDD tests for `hl7v2-cli` driven directly by `gherkin`.
//!
//! Run with: `cargo test -p hl7v2-cli --test bdd_tests`

use std::path::PathBuf;
use std::process::Command;

use gherkin::{Feature, GherkinEnv, Step, StepType};
use hl7v2_test_utils::fixtures::SampleMessages;
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, String>;

#[derive(Debug, Default)]
struct CliWorld {
    temp_dir: Option<TempDir>,
    input_file: Option<PathBuf>,
    output_file: Option<PathBuf>,
    profile_file: Option<PathBuf>,
    template_file: Option<PathBuf>,
    output_dir: Option<PathBuf>,
    result: Option<Result<std::process::Output, std::io::Error>>,
    command_args: Vec<String>,
}

impl CliWorld {
    fn cli_binary_path() -> PathBuf {
        PathBuf::from(env!("CARGO_BIN_EXE_hl7v2-cli"))
    }

    fn ensure_temp_dir(&mut self) -> TestResult<&TempDir> {
        if self.temp_dir.is_none() {
            let dir = TempDir::new().map_err(|err| format!("failed to create temp dir: {err}"))?;
            self.temp_dir = Some(dir);
        }
        self.temp_dir
            .as_ref()
            .ok_or_else(|| "temp dir should be initialized".to_string())
    }

    fn run_cli(&mut self) {
        let mut cmd = Command::new(Self::cli_binary_path());
        cmd.args(&self.command_args);
        self.result = Some(cmd.output());
    }

    fn command_succeeded(&self) -> bool {
        matches!(&self.result, Some(Ok(output)) if output.status.success())
    }

    fn stdout(&self) -> String {
        match &self.result {
            Some(Ok(output)) => String::from_utf8_lossy(&output.stdout).into_owned(),
            _ => String::new(),
        }
    }

    fn stderr(&self) -> String {
        match &self.result {
            Some(Ok(output)) => String::from_utf8_lossy(&output.stderr).into_owned(),
            _ => String::new(),
        }
    }

    fn exit_code(&self) -> Option<i32> {
        match &self.result {
            Some(Ok(output)) => output.status.code(),
            _ => None,
        }
    }

    fn run_step(&mut self, step: &Step) -> TestResult {
        match step.ty {
            StepType::Given => self.run_given(step.value.trim()),
            StepType::When => self.run_when(step.value.trim()),
            StepType::Then => self.run_then(step.value.trim()),
        }
    }

    fn run_given(&mut self, text: &str) -> TestResult {
        match text {
            "the hl7v2-cli binary is available" => {
                let binary_path = Self::cli_binary_path();
                if !binary_path.exists() {
                    return Err(format!(
                        "CLI binary should exist at {}",
                        binary_path.display()
                    ));
                }
                Ok(())
            }
            "a valid HL7 ADT^A01 message file" => {
                let path = self.ensure_temp_dir()?.path().join("test.hl7");
                std::fs::write(&path, SampleMessages::adt_a01().as_bytes())
                    .map_err(|err| format!("failed to write test.hl7: {err}"))?;
                self.input_file = Some(path);
                Ok(())
            }
            "an MLLP-framed HL7 message file" => {
                let path = self.ensure_temp_dir()?.path().join("test_mllp.hl7");
                let content = SampleMessages::adt_a01();
                let mut mllp_bytes = vec![0x0B];
                mllp_bytes.extend_from_slice(content.as_bytes());
                mllp_bytes.push(0x1C);
                mllp_bytes.push(0x0D);
                std::fs::write(&path, &mllp_bytes)
                    .map_err(|err| format!("failed to write test_mllp.hl7: {err}"))?;
                self.input_file = Some(path);
                Ok(())
            }
            "a non-existent file path" => {
                self.input_file = Some(PathBuf::from("/nonexistent/path/file.hl7"));
                Ok(())
            }
            "a file with invalid HL7 content" => {
                let path = self.ensure_temp_dir()?.path().join("invalid.hl7");
                std::fs::write(&path, b"This is not valid HL7 content")
                    .map_err(|err| format!("failed to write invalid.hl7: {err}"))?;
                self.input_file = Some(path);
                Ok(())
            }
            "an empty file" => {
                let path = self.ensure_temp_dir()?.path().join("empty.hl7");
                std::fs::write(&path, b"")
                    .map_err(|err| format!("failed to write empty.hl7: {err}"))?;
                self.input_file = Some(path);
                Ok(())
            }
            "a file with UTF-8 HL7 content" => {
                let path = self.ensure_temp_dir()?.path().join("utf8.hl7");
                let content = "MSH|^~\\&|Тест|Фасил|Recv|Fac|20250101000000||ADT^A01|MSG001|P|2.5.1\rPID|1||123456^^^HOSP^MR||Доу^Джон||19800101|M\r";
                std::fs::write(&path, content.as_bytes())
                    .map_err(|err| format!("failed to write utf8.hl7: {err}"))?;
                self.input_file = Some(path);
                Ok(())
            }
            "a file with a large HL7 message" => {
                let path = self.ensure_temp_dir()?.path().join("large.hl7");
                let mut content = String::from(
                    "MSH|^~\\&|App|Fac|Recv|Fac|20250101000000||ADT^A01|MSG001|P|2.5.1\r",
                );
                for i in 1..=100 {
                    content.push_str(&format!("NTE|{i}|Note segment number {i}\r"));
                }
                std::fs::write(&path, content.as_bytes())
                    .map_err(|err| format!("failed to write large.hl7: {err}"))?;
                self.input_file = Some(path);
                Ok(())
            }
            "an output file path" => {
                let path = self.ensure_temp_dir()?.path().join("output.hl7");
                self.output_file = Some(path);
                Ok(())
            }
            "a minimal validation profile" => {
                let path = self.ensure_temp_dir()?.path().join("profile.yaml");
                let profile =
                    "message_structure: ADT_A01\nversion: \"2.5.1\"\nsegments:\n  - id: MSH\n";
                std::fs::write(&path, profile.as_bytes())
                    .map_err(|err| format!("failed to write profile.yaml: {err}"))?;
                self.profile_file = Some(path);
                Ok(())
            }
            "a strict validation profile requiring ZZ1 segment" => {
                let path = self.ensure_temp_dir()?.path().join("strict_profile.yaml");
                let profile = "message_structure: ADT_A01\nversion: \"2.5.1\"\nsegments:\n  - id: MSH\n  - id: ZZ1\n";
                std::fs::write(&path, profile.as_bytes())
                    .map_err(|err| format!("failed to write strict_profile.yaml: {err}"))?;
                self.profile_file = Some(path);
                Ok(())
            }
            "a valid template YAML file" => {
                let path = self.ensure_temp_dir()?.path().join("template.yaml");
                let template = "name: \"ADT_A01 Template\"\ndelims: \"^~\\\\&\"\nsegments:\n  - \"MSH|^~\\\\&|TestApp|TestFac|RecvApp|RecvFac|20250101000000||ADT^A01|MSG001|P|2.5.1\"\n  - \"PID|1||12345^^^HOSP^MR||Doe^John||19800101|M\"\n";
                std::fs::write(&path, template.as_bytes())
                    .map_err(|err| format!("failed to write template.yaml: {err}"))?;
                self.template_file = Some(path);
                Ok(())
            }
            "an output directory" => {
                let path = self.ensure_temp_dir()?.path().join("generated");
                self.output_dir = Some(path);
                Ok(())
            }
            _ => Err(format!("unrecognized Given step: {text}")),
        }
    }

    fn run_when(&mut self, text: &str) -> TestResult {
        if let Some(command) = match_single_quoted(text, "I run \"", "\" with the file path") {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            self.command_args = vec![command.to_string(), input.to_string_lossy().into_owned()];
            self.run_cli();
            return Ok(());
        }
        if let Some((command, flag)) =
            match_two_quoted(text, "I run \"", "\" with the file path and \"", "\" flag")
        {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                input.to_string_lossy().into_owned(),
                flag.to_string(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some(command) =
            match_single_quoted(text, "I run \"", "\" with input and output paths")
        {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            let output = self
                .output_file
                .as_ref()
                .ok_or_else(|| "output file should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                input.to_string_lossy().into_owned(),
                "-o".to_string(),
                output.to_string_lossy().into_owned(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some((command, flag)) = match_two_quoted(
            text,
            "I run \"",
            "\" with input, output paths and \"",
            "\" flag",
        ) {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            let output = self
                .output_file
                .as_ref()
                .ok_or_else(|| "output file should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                input.to_string_lossy().into_owned(),
                "-o".to_string(),
                output.to_string_lossy().into_owned(),
                flag.to_string(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some(command) =
            match_single_quoted(text, "I run \"", "\" with the file and profile paths")
        {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            let profile = self
                .profile_file
                .as_ref()
                .ok_or_else(|| "profile file should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                input.to_string_lossy().into_owned(),
                "--profile".to_string(),
                profile.to_string_lossy().into_owned(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some(flag) = match_single_quoted(text, "I run \"val\" with \"", "\" flag") {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            let profile = self
                .profile_file
                .as_ref()
                .ok_or_else(|| "profile file should be set".to_string())?;
            self.command_args = vec![
                "val".to_string(),
                input.to_string_lossy().into_owned(),
                "--profile".to_string(),
                profile.to_string_lossy().into_owned(),
                flag.to_string(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some((command, code)) =
            match_two_quoted(text, "I run \"", "\" with the file path and code \"", "\"")
        {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                input.to_string_lossy().into_owned(),
                "--mode".to_string(),
                "original".to_string(),
                "--code".to_string(),
                code.to_string(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some((command, rest)) = text
            .strip_prefix("I run \"")
            .and_then(|s| s.split_once("\" with \""))
        {
            if let Some((flag, code)) = rest
                .strip_suffix('"')
                .and_then(|s| s.split_once("\" flag and code \""))
            {
                let input = self
                    .input_file
                    .as_ref()
                    .ok_or_else(|| "input file should be set".to_string())?;
                self.command_args = vec![
                    command.to_string(),
                    input.to_string_lossy().into_owned(),
                    "--mode".to_string(),
                    "original".to_string(),
                    flag.to_string(),
                    "--code".to_string(),
                    code.to_string(),
                ];
                self.run_cli();
                return Ok(());
            }
            if let Some((mode, code)) = rest
                .strip_prefix("--mode ")
                .and_then(|s| s.strip_suffix('"'))
                .and_then(|s| s.split_once("\" and code \""))
            {
                let input = self
                    .input_file
                    .as_ref()
                    .ok_or_else(|| "input file should be set".to_string())?;
                self.command_args = vec![
                    command.to_string(),
                    input.to_string_lossy().into_owned(),
                    "--mode".to_string(),
                    mode.to_string(),
                    "--code".to_string(),
                    code.to_string(),
                ];
                self.run_cli();
                return Ok(());
            }
        }
        if let Some((command, code)) =
            match_two_quoted(text, "I run \"", "\" with invalid code \"", "\"")
        {
            let input = self
                .input_file
                .as_ref()
                .ok_or_else(|| "input file should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                input.to_string_lossy().into_owned(),
                "--mode".to_string(),
                "original".to_string(),
                "--code".to_string(),
                code.to_string(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some(command) =
            match_single_quoted(text, "I run \"", "\" with the template and output paths")
        {
            let template = self
                .template_file
                .as_ref()
                .ok_or_else(|| "template file should be set".to_string())?;
            let output = self
                .output_dir
                .as_ref()
                .ok_or_else(|| "output dir should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                "--profile".to_string(),
                template.to_string_lossy().into_owned(),
                "--seed".to_string(),
                "42".to_string(),
                "--count".to_string(),
                "1".to_string(),
                "--out".to_string(),
                output.to_string_lossy().into_owned(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some((command, count)) = text
            .strip_prefix("I run \"")
            .and_then(|s| s.split_once("\" with count "))
            && count.chars().all(|c| c.is_ascii_digit())
            && !count.is_empty()
        {
            let template = self
                .template_file
                .as_ref()
                .ok_or_else(|| "template file should be set".to_string())?;
            let output = self
                .output_dir
                .as_ref()
                .ok_or_else(|| "output dir should be set".to_string())?;
            self.command_args = vec![
                command.to_string(),
                "--profile".to_string(),
                template.to_string_lossy().into_owned(),
                "--seed".to_string(),
                "42".to_string(),
                "--count".to_string(),
                count.to_string(),
                "--out".to_string(),
                output.to_string_lossy().into_owned(),
            ];
            self.run_cli();
            return Ok(());
        }
        if text == "I run \"gen\" with \"--stats\" flag" {
            let template = self
                .template_file
                .as_ref()
                .ok_or_else(|| "template file should be set".to_string())?;
            let output = self
                .output_dir
                .as_ref()
                .ok_or_else(|| "output dir should be set".to_string())?;
            self.command_args = vec![
                "gen".to_string(),
                "--profile".to_string(),
                template.to_string_lossy().into_owned(),
                "--seed".to_string(),
                "42".to_string(),
                "--count".to_string(),
                "1".to_string(),
                "--out".to_string(),
                output.to_string_lossy().into_owned(),
                "--stats".to_string(),
            ];
            self.run_cli();
            return Ok(());
        }
        if let Some(flag) = match_single_quoted(text, "I run the command with \"", "\"") {
            self.command_args = vec![flag.to_string()];
            self.run_cli();
            return Ok(());
        }
        if let Some((command, flag)) = match_two_quoted(text, "I run \"", "\" with \"", "\"") {
            self.command_args = vec![command.to_string(), flag.to_string()];
            self.run_cli();
            return Ok(());
        }
        if text == "I run an invalid command" {
            self.command_args = vec!["invalid-command".to_string()];
            self.run_cli();
            return Ok(());
        }
        if let Some(command) = match_single_quoted(text, "I run \"", "\" without arguments") {
            self.command_args = vec![command.to_string()];
            self.run_cli();
            return Ok(());
        }

        Err(format!("unrecognized When step: {text}"))
    }

    fn run_then(&mut self, text: &str) -> TestResult {
        match text {
            "the command should succeed" => {
                if !self.command_succeeded() {
                    return Err(format!(
                        "command should succeed but failed with stderr: {}",
                        self.stderr()
                    ));
                }
                Ok(())
            }
            "the command should fail" => {
                if self.command_succeeded() {
                    return Err(format!(
                        "command should fail but succeeded with stdout: {}",
                        self.stdout()
                    ));
                }
                Ok(())
            }
            "the command should fail with non-zero exit code" => {
                let code = self.exit_code();
                if code.is_some_and(|c| c == 0) {
                    return Err(format!(
                        "command should have non-zero exit code, got {code:?}"
                    ));
                }
                Ok(())
            }
            "the output should be valid JSON" => {
                let stdout = self.stdout();
                serde_json::from_str::<serde_json::Value>(&stdout)
                    .map_err(|err| format!("output should be valid JSON ({err}), got: {stdout}"))?;
                Ok(())
            }
            "the output should be formatted JSON" => {
                let stdout = self.stdout();
                if !stdout.contains('\n') {
                    return Err("formatted JSON should contain newlines".to_string());
                }
                serde_json::from_str::<serde_json::Value>(&stdout)
                    .map_err(|err| format!("output should be valid JSON ({err})"))?;
                Ok(())
            }
            "the error output should contain \"Error\"" => {
                let stderr = self.stderr();
                if !stderr.contains("Error") {
                    return Err(format!("stderr should contain 'Error', got: {stderr}"));
                }
                Ok(())
            }
            "the error should indicate file not found" => {
                let stderr = self.stderr();
                if !(stderr.contains("Error")
                    || stderr.contains("not found")
                    || stderr.contains("No such"))
                {
                    return Err(format!("error should indicate file not found: {stderr}"));
                }
                Ok(())
            }
            "the error should indicate unknown command" => {
                let stderr = self.stderr();
                if !stderr.contains("error") && stderr.is_empty() {
                    return Err(format!("error should indicate unknown command: {stderr}"));
                }
                Ok(())
            }
            "the output should indicate validation issues" => {
                let output = self.stdout();
                let stderr = self.stderr();
                if !(output.contains("issues")
                    || output.contains("Error")
                    || stderr.contains("issues")
                    || stderr.contains("Error"))
                {
                    return Err("output should indicate validation issues".to_string());
                }
                Ok(())
            }
            "the output file should exist" => {
                let output = self
                    .output_file
                    .as_ref()
                    .ok_or_else(|| "output file should be set".to_string())?;
                if !output.exists() {
                    return Err(format!("output file should exist at {}", output.display()));
                }
                Ok(())
            }
            "the output file should be valid HL7" => {
                let output = self
                    .output_file
                    .as_ref()
                    .ok_or_else(|| "output file should be set".to_string())?;
                let content = std::fs::read(output)
                    .map_err(|err| format!("failed to read output file: {err}"))?;
                hl7v2::parse(&content)
                    .map_err(|err| format!("output file should be valid HL7: {err}"))?;
                Ok(())
            }
            "the output should start with MLLP start block" => {
                let Some(Ok(output)) = &self.result else {
                    return Err("no command result available".to_string());
                };
                if output.stdout.first().copied() != Some(0x0B) {
                    return Err("output should start with MLLP start block (0x0B)".to_string());
                }
                Ok(())
            }
            "the output should be a valid HL7 ACK message" => {
                let stdout = self.stdout();
                let msg = hl7v2::parse(stdout.as_bytes())
                    .map_err(|err| format!("ACK output should be valid HL7: {err}"))?;
                if !msg.segments.iter().any(|s| &s.id == b"MSA") {
                    return Err("ACK should contain MSA segment".to_string());
                }
                Ok(())
            }
            "the output directory should contain generated messages" => {
                let output_dir = self
                    .output_dir
                    .as_ref()
                    .ok_or_else(|| "output dir should be set".to_string())?;
                if !output_dir.exists() {
                    return Err("output directory should exist".to_string());
                }
                let count = std::fs::read_dir(output_dir)
                    .map(std::iter::Iterator::count)
                    .unwrap_or(0);
                if count == 0 {
                    return Err("output directory should contain at least one message".to_string());
                }
                Ok(())
            }
            "the output should contain generation statistics" => {
                let stdout = self.stdout();
                if !(stdout.contains("Statistics") || stdout.contains("generated")) {
                    return Err(format!(
                        "output should contain generation statistics: {stdout}"
                    ));
                }
                Ok(())
            }
            _ => {
                if let Some(segment) =
                    match_single_quoted(text, "the output should contain segment \"", "\"")
                {
                    let stdout = self.stdout();
                    if !stdout.contains(segment) {
                        return Err(format!(
                            "output should contain segment {segment}, got: {stdout}"
                        ));
                    }
                    return Ok(());
                }
                if let Some(expected) =
                    match_single_quoted(text, "the output should contain \"", "\"")
                {
                    let stdout = self.stdout();
                    if !stdout.contains(expected) {
                        return Err(format!("output should contain '{expected}', got: {stdout}"));
                    }
                    return Ok(());
                }
                if let Some(count_str) = text
                    .strip_prefix("the output directory should contain ")
                    .and_then(|s| s.strip_suffix(" messages"))
                {
                    let expected: usize = count_str
                        .parse()
                        .map_err(|err| format!("invalid expected count '{count_str}': {err}"))?;
                    let output_dir = self
                        .output_dir
                        .as_ref()
                        .ok_or_else(|| "output dir should be set".to_string())?;
                    let actual = std::fs::read_dir(output_dir)
                        .map(std::iter::Iterator::count)
                        .unwrap_or(0);
                    if actual < expected {
                        return Err(format!(
                            "output directory should contain at least {expected} messages, got {actual}"
                        ));
                    }
                    return Ok(());
                }
                Err(format!("unrecognized Then step: {text}"))
            }
        }
    }
}

fn match_single_quoted<'a>(text: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let inner = text.strip_prefix(prefix)?.strip_suffix(suffix)?;
    if inner.contains('"') {
        None
    } else {
        Some(inner)
    }
}

fn match_two_quoted<'a>(
    text: &'a str,
    prefix: &str,
    middle: &str,
    suffix: &str,
) -> Option<(&'a str, &'a str)> {
    let rest = text.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let (first, second) = rest.split_once(middle)?;
    if first.contains('"') || second.contains('"') {
        None
    } else {
        Some((first, second))
    }
}

#[test]
fn cli_feature_scenarios_pass() -> Result<(), Box<dyn std::error::Error>> {
    let feature_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("features/cli.feature");
    let feature = Feature::parse_path(&feature_path, GherkinEnv::default())
        .map_err(|err| format!("failed to parse {}: {err}", feature_path.display()))?;

    if feature.scenarios.is_empty() {
        return Err("expected at least one scenario in cli.feature".into());
    }

    for scenario in &feature.scenarios {
        let mut world = CliWorld::default();
        if let Some(background) = &feature.background {
            for step in &background.steps {
                world.run_step(step).map_err(|err| {
                    format!(
                        "scenario '{}' background step '{} {}' failed: {err}",
                        scenario.name, step.keyword, step.value
                    )
                })?;
            }
        }
        for step in &scenario.steps {
            world.run_step(step).map_err(|err| {
                format!(
                    "scenario '{}' step '{} {}' failed: {err}",
                    scenario.name, step.keyword, step.value
                )
            })?;
        }
    }

    Ok(())
}
