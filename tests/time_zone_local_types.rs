//! `ActiveSupport::TimeZone#local` types as a Time: a zone's civil time
//! (`ActiveSupport::TimeZone[ZONE].local(date.year, date.month, date.day)`)
//! and everything chained on it (`to_date`, `iso8601`) used to resolve to
//! nothing, which made the readers of a period built from it untyped.

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::ty::Ty;

const CLOCK: &str = r#"class Clock
  ZONE = "Brasilia".freeze

  def self.start
    ActiveSupport::TimeZone.new("Brasilia", nil).local(2026, 12, 9)
  end

  def self.first_day
    ActiveSupport::TimeZone.all.first.local(2026, 12, 9, 10, 30).to_date.iso8601
  end
end
"#;

fn body_ty(app: &roundhouse::App, method: &str) -> Option<Ty> {
    app.library_classes
        .iter()
        .find(|c| c.name.0.as_str() == "Clock")
        .and_then(|c| c.methods.iter().find(|m| m.name.as_str() == method))
        .and_then(|m| m.body.ty.clone())
}

#[test]
fn a_zone_local_time_and_its_chain_are_typed() {
    let tree = HashMap::from([(PathBuf::from("lib/clock.rb"), CLOCK.as_bytes().to_vec())]);
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest");
    roundhouse::session::analyze_and_lower(&mut app);
    assert_eq!(body_ty(&app, "start"), Some(Ty::Time));
    assert_eq!(body_ty(&app, "first_day"), Some(Ty::Str));
}
