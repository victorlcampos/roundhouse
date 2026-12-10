//! A guard that only lets a non-nil value through, over a value that can
//! only be nil. `x&.foo` reads as `x && x.foo`, and Ruby never runs
//! `x.foo` when `x` is nil, nor the body of `if x` / `unless x.nil?`.
//! The analyzer narrowed `x` to "not nil" there by peeling nil from its
//! type, which left a bare `nil` as it was, and the unreachable
//! `x.foo` was reported as `no known method foo on nil`.
//!
//! aboard hit it in a controller helper `back(card, flash)` whose only
//! typed call site passed `nil`: the others passed a `card` assigned
//! inside the `begin` that a `rescue` reads, and the rescue read it as
//! unknown. Both halves are covered here.

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::analyze::{diagnose, Analyzer};
use roundhouse::diagnostic::{Diagnostic, DiagnosticKind};
use roundhouse::ingest::ingest_app_from_tree;

const SCHEMA: &str = "ActiveRecord::Schema.define(version: 1) do\n  create_table :widgets do |t|\n    t.string :name\n  end\nend\n";
const APPLICATION_RECORD: &str = "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n";
const WIDGET: &str = "class Widget < ApplicationRecord\nend\n";
const APPLICATION_CONTROLLER: &str = "class ApplicationController < ActionController::Base\nend\n";
const ROUTES: &str = "Rails.application.routes.draw do\n  resources :widgets\n  resources :probes\nend\n";

fn dispatch_failures(path: &str, source: &str) -> Vec<Diagnostic> {
    let mut app = ingest_app_from_tree(HashMap::from([
        (PathBuf::from("db/schema.rb"), SCHEMA.as_bytes().to_vec()),
        (PathBuf::from("app/models/application_record.rb"), APPLICATION_RECORD.as_bytes().to_vec()),
        (PathBuf::from("app/models/widget.rb"), WIDGET.as_bytes().to_vec()),
        (PathBuf::from("app/controllers/application_controller.rb"), APPLICATION_CONTROLLER.as_bytes().to_vec()),
        (PathBuf::from("config/routes.rb"), ROUTES.as_bytes().to_vec()),
        (PathBuf::from(path), source.as_bytes().to_vec()),
    ]))
    .expect("ingest");
    Analyzer::new(&app).analyze(&mut app);
    diagnose(&app)
        .into_iter()
        .filter(|d| matches!(d.kind, DiagnosticKind::SendDispatchFailed { .. }))
        .collect()
}

#[test]
fn safe_navigation_on_a_nil_local_is_not_a_dispatch_failure() {
    let source = r#"class ProbesController < ApplicationController
  def id_of
    widget = nil
    widget&.name
  end

  def chained
    widget = nil
    widget&.name&.upcase
  end

  def anded
    widget = nil
    widget && widget.name
  end

  def literal
    nil&.id
  end
end
"#;
    let failures = dispatch_failures("app/controllers/probes_controller.rb", source);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn a_truthiness_guard_on_a_nil_local_is_not_a_dispatch_failure() {
    let source = r#"class ProbesController < ApplicationController
  def when_present
    widget = nil
    if widget
      widget.name
    end
  end

  def unless_nil
    widget = nil
    widget.name unless widget.nil?
  end

  def early_return
    widget = nil
    return unless widget
    widget.name
  end
end
"#;
    let failures = dispatch_failures("app/controllers/probes_controller.rb", source);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn a_nil_local_still_fails_where_the_call_runs() {
    // The guard is what makes the call unreachable: an unguarded call on
    // a nil local runs, and is still reported.
    let source = r#"class ProbesController < ApplicationController
  def unguarded
    widget = nil
    widget.name
  end
end
"#;
    let failures = dispatch_failures("app/controllers/probes_controller.rb", source);
    assert_eq!(failures.len(), 1, "{failures:?}");
}

#[test]
fn a_helper_called_with_nil_and_with_a_record_from_a_rescue() {
    // `widget` is assigned in the body the rescue guards, so the rescue
    // sees it as a Widget or nil, and `back`'s parameter is
    // `Widget | nil`, not the `nil` of the one call site in the body.
    let source = r#"class WidgetsController < ApplicationController
  def update
    widget = Widget.find(params[:id])
    widget.save!
    back(nil, "saved")
  rescue ActiveRecord::RecordInvalid => e
    back(widget, e.message)
  end

  private

  def back(widget, message)
    redirect_to widgets_path(widget: widget&.id), notice: message
  end
end
"#;
    let failures = dispatch_failures("app/controllers/widgets_controller.rb", source);
    assert!(failures.is_empty(), "{failures:?}");
}
