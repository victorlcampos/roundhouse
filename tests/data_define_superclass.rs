//! `class X < Data.define(:a, :b)`: the superclass is an expression Ruby
//! evaluates when the class loads, creating an anonymous Data class whose
//! readers and constructor `X` inherits. Ingest used to drop it ("the class
//! is emitted without it"), so the emitted `X.new(a: 1)` reached
//! `BasicObject#initialize` and the readers were never defined.

use std::collections::HashMap;
use std::path::PathBuf;

const DURATION: &str = r##"class StepDuration < Data.define(:column, :count, :average)
  MIN_SAMPLE = 3

  def self.of(column, values)
    return new(column: column, count: 0, average: nil) if values.empty?

    new(column: column, count: values.size, average: values.sum / values.size)
  end

  def sufficient? = count >= MIN_SAMPLE

  def label = "#{column}: #{count}"
end
"##;

fn ingest(files: &[(&str, &str)]) -> roundhouse::App {
    let tree = files
        .iter()
        .map(|(path, source)| (PathBuf::from(path), source.as_bytes().to_vec()))
        .collect::<HashMap<_, _>>();
    roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest")
}

fn errors(app: &mut roundhouse::App) -> Vec<roundhouse::diagnostic::Diagnostic> {
    roundhouse::session::analyze_and_lower(app);
    roundhouse::analyze::diagnose(app)
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == roundhouse::diagnostic::Severity::Error)
        .collect()
}

#[test]
fn a_data_define_superclass_keeps_the_class_a_data_class() {
    for path in ["app/models/step_duration.rb", "lib/step_duration.rb"] {
        let mut app = ingest(&[(path, DURATION)]);
        let class = app
            .library_classes
            .iter()
            .find(|c| c.name.0.as_str() == "StepDuration")
            .unwrap_or_else(|| panic!("{path}: no StepDuration"));
        assert!(class.parent.is_some(), "{path}: the Data superclass was dropped");
        let diagnostics = errors(&mut app);
        assert!(diagnostics.is_empty(), "{path}: {diagnostics:?}");
        let files = roundhouse::emit::ruby::emit_library(&app);
        let ruby: String = files
            .iter()
            .filter(|f| f.path.to_string_lossy().contains("step_duration"))
            .map(|f| f.content.clone())
            .collect();
        assert_eq!(ruby.matches("Data.define(:column, :count, :average)").count(), 1, "{path}: {ruby}");
        assert!(ruby.contains("def sufficient?"), "{path}: {ruby}");
        assert!(ruby.contains("MIN_SAMPLE"), "{path}: {ruby}");
    }
}

/// Writes the emitted library to a scratch directory, requires every
/// file, and runs `script` after them on the host `ruby`.
fn run_on_ruby(tag: &str, files: &[roundhouse::emit::EmittedFile], script: &str) {
    let dir = std::env::temp_dir().join(format!("rh-data-superclass-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut requires = String::new();
    for file in files {
        let target = dir.join(&file.path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, &file.content).unwrap();
        if file.path.extension().is_some_and(|e| e == "rb") {
            requires.push_str(&format!("require {:?}\n", target.to_string_lossy()));
        }
    }
    let output = std::process::Command::new("ruby")
        .arg("-e")
        .arg(format!("{requires}{script}puts 'ok'\n"))
        .output()
        .expect("ruby");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.trim() == "ok",
        "{}\n{}\n{:#?}",
        stdout,
        String::from_utf8_lossy(&output.stderr),
        files.iter().map(|f| (f.path.clone(), f.content.clone())).collect::<Vec<_>>()
    );
}

/// The emitted tree loads and behaves like the source: keyword and
/// positional construction, inherited readers, class methods, constants in
/// the class's own lexical scope, `with`, and value equality.
#[test]
fn the_emitted_data_subclass_runs_on_ruby() {
    let app = ingest(&[("lib/step_duration.rb", DURATION)]);
    let files = roundhouse::emit::ruby::emit_library(&app);
    run_on_ruby(
        "duration",
        &files,
        "a = StepDuration.of(\"build\", [1.0, 2.0, 3.0])\n\
         raise a.inspect unless a.count == 3 && a.average == 2.0 && a.sufficient?\n\
         raise a.label unless a.label == \"build: 3\"\n\
         b = StepDuration.new(\"x\", 1, nil)\n\
         raise b.inspect if b.sufficient?\n\
         raise 'with' unless b.with(count: 5).sufficient?\n\
         raise 'eq' unless StepDuration.new(column: \"x\", count: 1, average: nil) == b\n\
         raise 'data' unless StepDuration.ancestors.include?(Data) && StepDuration.members == [:column, :count, :average]\n\
         raise 'const' unless StepDuration::MIN_SAMPLE == 3\n",
    );
}

/// The shape of a news entry: an `initialize` of its own that normalizes
/// keywords and hands them to `super`, a reader overridden through `super`,
/// a nested `Data.define` with a block, and a class nested in a module.
const ENTRY: &str = r##"module News
  class Entry < Data.define(:title, :area, :key)
    AREAS = { "inbox" => "Caixa" }.freeze
    Guide = Data.define(:where) do
      def label = "em #{where}"
    end

    def initialize(title:, area:, key: nil)
      raise ArgumentError, "área #{area}" unless AREAS.key?(area)

      super(title: title.strip, area: area, key: key || title.downcase)
    end

    def title = "#{super}!"

    def area_label = AREAS.fetch(area)

    def self.build(title) = new(title: title, area: "inbox")
  end
end
"##;

#[test]
fn a_data_subclass_with_its_own_initialize_and_reader_overrides_runs_on_ruby() {
    for path in ["app/models/news/entry.rb", "lib/news/entry.rb"] {
        let mut app = ingest(&[(path, ENTRY)]);
        let diagnostics = errors(&mut app);
        assert!(diagnostics.is_empty(), "{path}: {diagnostics:?}");
        let app = ingest(&[(path, ENTRY)]);
        let files = roundhouse::emit::ruby::emit_library(&app);
        run_on_ruby(
            "entry",
            &files,
            "e = News::Entry.build(\" Hello \")\n\
             raise e.title unless e.title == \"Hello!\"\n\
             raise e.key unless e.key == \" hello \"\n\
             raise e.area_label unless e.area_label == \"Caixa\"\n\
             raise 'guide' unless News::Entry::Guide.new(where: \"x\").label == \"em x\"\n\
             begin; News::Entry.new(title: \"a\", area: \"z\"); raise 'no raise'; rescue ArgumentError; end\n\
             raise 'data' unless News::Entry.ancestors.include?(Data)\n",
        );
    }
}
