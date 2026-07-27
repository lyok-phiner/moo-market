use std::fs;
use std::path::Path;

fn visit_dirs(dir: &Path, cb: &mut dyn FnMut(&Path)) {
    if dir.is_dir() {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    visit_dirs(&path, cb);
                } else {
                    cb(&path);
                }
            }
        }
    }
}

#[test]
fn status_writers_use_publish_status() {
    let mut failures = Vec::new();

    visit_dirs(Path::new("src"), &mut |path| {
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            return;
        }

        // Allowed files:
        // app_status.rs: the single synchronization point (`*last_error = text;`).
        // app.rs: model definition and matching `last_error` in screen state.
        let file_name = path.file_name().unwrap().to_str().unwrap();
        if file_name == "app_status.rs"
            || file_name == "app.rs"
            || file_name == "model_types.rs"
            || file_name == "model_test_fixtures.rs"
            || path.to_string_lossy().contains("src/tui/chart_graphics/")
        {
            return;
        }

        let content = fs::read_to_string(path).unwrap();
        for (i, line) in content.lines().enumerate() {
            let line_trim = line.trim();
            // Direct assignment to legacy fields should be banned
            if (line_trim.contains("last_error =") && !line_trim.contains("let "))
                || line_trim.contains("*last_error =")
                || (line_trim.contains("live_update_error =") && !line_trim.contains("let "))
                || (line_trim.contains("status_text =") && !line_trim.contains("let "))
            {
                // Make sure it's not a comment or assert
                if !line_trim.starts_with("//")
                    && !line_trim.starts_with("assert")
                    && !line_trim.contains("== ")
                    && !line_trim.contains("!=")
                {
                    failures.push(format!("{}:{}: {}", path.display(), i + 1, line_trim));
                }
            }
        }
    });

    if !failures.is_empty() {
        panic!(
            "Found raw assignments to legacy status fields. Use publish_status instead!\n{}",
            failures.join("\n")
        );
    }
}
