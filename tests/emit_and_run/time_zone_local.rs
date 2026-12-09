//! `ActiveSupport::TimeZone#local`: the civil time given, read in that
//! zone, as activesupport 8.1.4 answers it. The runtime's zone had no
//! `local`, so `ActiveSupport::TimeZone["Brasilia"].local(y, m, d)` (a
//! period's first day at midnight in Brasília) reached no method and
//! everything built on it, its `to_date` included, came out untyped.

use super::emit_and_run;

fn app(expression: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog().edit(
        "app/views/articles/_form.html.erb",
        "    <%= form.label :body %>\n",
        &format!("    <p id=\"local\"><%= {expression} %></p>\n    <%= form.label :body %>\n"),
    )
}

const TEST: &str = r#"require "test_helper"

class TimeZoneLocalControllerTest < ActionDispatch::IntegrationTest
  test "local reads the civil time in the zone" do
    get new_article_url
    assert_response :success
    assert_select "p#local", "EXPECTED"
  end
end
"#;

/// A zone with no daylight saving, one in summer time (New York in July),
/// one in standard time (January), the defaults for the omitted parts,
/// and the date the period reads back.
#[test]
fn time_zone_local_answers_what_rails_answers() {
    for (expression, expected) in [
        ("ActiveSupport::TimeZone[\"Brasilia\"].local(2026, 12, 9, 10, 30).iso8601", "2026-12-09T10:30:00-03:00"),
        ("ActiveSupport::TimeZone[\"Eastern Time (US & Canada)\"].local(2026, 7, 1).iso8601", "2026-07-01T00:00:00-04:00"),
        ("ActiveSupport::TimeZone[\"Eastern Time (US & Canada)\"].local(2026, 1, 1).iso8601", "2026-01-01T00:00:00-05:00"),
        ("ActiveSupport::TimeZone[\"Tokyo\"].local(2026).iso8601", "2026-01-01T00:00:00+09:00"),
        ("ActiveSupport::TimeZone[\"Brasilia\"].local(2026, 12, 31, 23, 59, 59).to_date.iso8601", "2026-12-31"),
    ] {
        app(expression)
            .write("test/controllers/time_zone_local_controller_test.rb", &TEST.replace("EXPECTED", expected))
            .run_test("test/controllers/time_zone_local_controller_test.rb")
            .assert_passes();
    }
}
