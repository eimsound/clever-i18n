use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use clever_i18n_core::{
    InitStarterError, ProjectSummary, check_loaded_project_summary, generate_loaded_project_code,
    init_starter, load_project_sources_from_str,
};

#[derive(Debug, Parser)]
#[command(
    name = "clever-i18n",
    version,
    about = "Ahead-of-time Fluent (.ftl) validator and CleverLang i18n code generator"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate clever-i18n.toml and all Fluent (.ftl) locale resources
    Check {
        /// Path to clever-i18n.toml
        #[arg(short = 'c', long, default_value = "clever-i18n.toml")]
        config: PathBuf,
    },
    /// Generate strongly typed CleverLang (.clvr) localization code
    Gen {
        /// Path to clever-i18n.toml
        #[arg(short = 'c', long, default_value = "clever-i18n.toml")]
        config: PathBuf,
        /// Verify generated output matches the existing file without writing
        #[arg(long)]
        check: bool,
    },
    /// Scaffold a minimal clever-i18n.toml and default locale directory
    Init {
        /// Target directory for initialization
        #[arg(value_name = "DIR", default_value = ".")]
        directory: PathBuf,
        /// Optional CleverLang package declaration for generated code (e.g. `app.i18n`)
        #[arg(long)]
        package: Option<String>,
        /// Default BCP-47 locale tag to initialize
        #[arg(long, default_value = "en")]
        default_locale: String,
        /// Overwrite existing clever-i18n.toml or starter .ftl file
        #[arg(long)]
        force: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Check { config } => run_check(&config),
        Command::Gen { config, check } => run_gen(&config, check),
        Command::Init {
            directory,
            package,
            default_locale,
            force,
        } => run_init(&directory, package.as_deref(), &default_locale, force),
    }
}

fn pluralize(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("{count} {singular}")
    } else {
        format!("{count} {plural}")
    }
}

fn format_summary(summary: ProjectSummary) -> String {
    format!(
        "{}, {}, {}",
        pluralize(summary.locales, "locale", "locales"),
        pluralize(summary.entries, "entry", "entries"),
        pluralize(summary.enums, "enum", "enums"),
    )
}

fn read_config_source(config_path: &Path) -> Result<String, ExitCode> {
    fs::read_to_string(config_path).map_err(|error| {
        eprintln!(
            "error: failed to read config '{}': {error}",
            config_path.display()
        );
        ExitCode::from(2)
    })
}

fn run_check(config_path: &Path) -> ExitCode {
    let config_source = match read_config_source(config_path) {
        Ok(source) => source,
        Err(code) => return code,
    };

    let loaded = match load_project_sources_from_str(config_path, &config_source) {
        Ok(loaded) => loaded,
        Err(diagnostics) => {
            eprintln!("{}", diagnostics.render_all());
            return ExitCode::from(1);
        }
    };

    match check_loaded_project_summary(loaded) {
        Ok(summary) => {
            println!(
                "ok: {} ({})",
                format_summary(summary),
                config_path.display()
            );
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            eprintln!("{}", diagnostics.render_all());
            ExitCode::from(1)
        }
    }
}

fn run_gen(config_path: &Path, check_only: bool) -> ExitCode {
    let config_source = match read_config_source(config_path) {
        Ok(source) => source,
        Err(code) => return code,
    };

    let loaded = match load_project_sources_from_str(config_path, &config_source) {
        Ok(loaded) => loaded,
        Err(diagnostics) => {
            eprintln!("{}", diagnostics.render_all());
            return ExitCode::from(1);
        }
    };

    let generated = match generate_loaded_project_code(loaded) {
        Ok(output) => output,
        Err(diagnostics) => {
            eprintln!("{}", diagnostics.render_all());
            return ExitCode::from(1);
        }
    };

    let output_path = &generated.output_path;
    let expected_bytes = generated.code.as_bytes();
    let summary = format_summary(generated.summary);

    if check_only {
        return match fs::read(output_path) {
            Ok(existing) if existing == expected_bytes => {
                println!("up to date: {} ({summary})", output_path.display());
                ExitCode::SUCCESS
            }
            Ok(_) => {
                eprintln!(
                    "generated file is out of date: {}; run clever-i18n gen to update",
                    output_path.display()
                );
                ExitCode::from(1)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                eprintln!(
                    "generated file is out of date: {}; run clever-i18n gen to update",
                    output_path.display()
                );
                ExitCode::from(1)
            }
            Err(error) => {
                eprintln!(
                    "error: failed to read generated file `{}`: {error}",
                    output_path.display()
                );
                ExitCode::from(2)
            }
        };
    }

    match fs::read(output_path) {
        Ok(existing) if existing == expected_bytes => {
            println!("unchanged: {} ({summary})", output_path.display());
            return ExitCode::SUCCESS;
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            eprintln!(
                "error: failed to read existing output file `{}`: {error}",
                output_path.display()
            );
            return ExitCode::from(2);
        }
    }

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = fs::create_dir_all(parent)
    {
        eprintln!(
            "error: failed to create parent directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::from(2);
    }

    if let Err(error) = fs::write(output_path, expected_bytes) {
        eprintln!(
            "error: failed to write generated file `{}`: {error}",
            output_path.display()
        );
        return ExitCode::from(2);
    }

    println!("wrote: {} ({summary})", output_path.display());
    ExitCode::SUCCESS
}

fn run_init(
    directory: &Path,
    package: Option<&str>,
    default_locale: &str,
    force: bool,
) -> ExitCode {
    let starter = match init_starter(default_locale, package) {
        Ok(output) => output,
        Err(InitStarterError::InvalidLocale(error)) => {
            eprintln!("error: invalid --default-locale `{default_locale}`: {error}");
            return ExitCode::from(2);
        }
        Err(InitStarterError::InvalidPackage(message)) => {
            eprintln!("error: invalid --package: {message}");
            return ExitCode::from(2);
        }
    };

    let config_path = directory.join("clever-i18n.toml");
    let ftl_path = directory
        .join("locales")
        .join(&starter.canonical_locale)
        .join("main.ftl");

    if !force {
        let mut existing = Vec::new();
        if config_path.exists() {
            existing.push(config_path.display().to_string());
        }
        if ftl_path.exists() {
            existing.push(ftl_path.display().to_string());
        }
        if !existing.is_empty() {
            eprintln!(
                "error: refusing to overwrite existing file(s): {}; pass --force to overwrite",
                existing.join(", ")
            );
            return ExitCode::from(1);
        }
    }

    if let Some(parent) = ftl_path.parent()
        && let Err(error) = fs::create_dir_all(parent)
    {
        eprintln!(
            "error: failed to create locale directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::from(2);
    }

    if let Err(error) = fs::write(&config_path, &starter.config_toml) {
        eprintln!(
            "error: failed to write config `{}`: {error}",
            config_path.display()
        );
        return ExitCode::from(2);
    }

    if let Err(error) = fs::write(&ftl_path, &starter.starter_ftl) {
        eprintln!(
            "error: failed to write starter Fluent file `{}`: {error}",
            ftl_path.display()
        );
        return ExitCode::from(2);
    }

    println!(
        "initialized clever-i18n project in {} (locale: {})",
        directory.display(),
        starter.canonical_locale
    );
    println!("  wrote: {}", config_path.display());
    println!("  wrote: {}", ftl_path.display());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_all_subcommands() {
        let check = Cli::try_parse_from(["clever-i18n", "check", "-c", "app/clever-i18n.toml"])
            .expect("check should parse");
        assert!(matches!(
            check.command,
            Command::Check { config } if config == Path::new("app/clever-i18n.toml")
        ));

        let generate_command =
            Cli::try_parse_from(["clever-i18n", "gen", "--check"]).expect("gen should parse");
        assert!(matches!(
            generate_command.command,
            Command::Gen { config, check: true } if config == Path::new("clever-i18n.toml")
        ));

        let init = Cli::try_parse_from([
            "clever-i18n",
            "init",
            "demo",
            "--package",
            "demo.i18n",
            "--default-locale",
            "zh-Hans",
            "--force",
        ])
        .expect("init should parse");
        assert!(matches!(
            init.command,
            Command::Init {
                directory,
                package: Some(package_name),
                default_locale,
                force: true
            } if directory == Path::new("demo")
                && package_name == "demo.i18n"
                && default_locale == "zh-Hans"
        ));
    }

    #[test]
    fn starter_delegates_to_clever_compiler() {
        let english = init_starter("en", None).expect("en starter");
        assert_eq!(english.canonical_locale, "en");
        assert!(english.starter_ftl.contains("[one] One item"));

        let chinese = init_starter("zh_hans", Some("app.i18n")).expect("zh-Hans starter");
        assert_eq!(chinese.canonical_locale, "zh-Hans");
        assert!(!chinese.starter_ftl.contains("[one]"));
        assert!(chinese.config_toml.contains("package = \"app.i18n\""));

        assert!(matches!(
            init_starter("en", Some("self.i18n")),
            Err(InitStarterError::InvalidPackage(_))
        ));
        assert!(matches!(
            init_starter("123", None),
            Err(InitStarterError::InvalidLocale(_))
        ));
    }
}
