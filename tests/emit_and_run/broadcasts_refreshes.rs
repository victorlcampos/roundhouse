use super::emit_and_run;

/// `broadcasts_refreshes` / `broadcasts_refreshes_to` — turbo-rails 2.0's
/// page-refresh macros, which install commit hooks that send
/// `<turbo-stream action="refresh">` to a stream:
///
/// ```text
/// def broadcasts_refreshes_to(stream)
///   after_commit -> { broadcast_refresh_later_to(stream.try(:call, self) || send(stream)) }
/// end
///
/// def broadcasts_refreshes(stream = model_name.plural)
///   after_create_commit  -> { broadcast_refresh_later_to(stream) }
///   after_update_commit  -> { broadcast_refresh_later }
///   after_destroy_commit -> { broadcast_refresh }
/// end
/// ```
///
/// Both were unclaimed (an error on every target). The overlay gives
/// real-blog's Article the bare macro and Comment the two `_to` forms
/// (an association symbol, and a lambda returning `[record.assoc,
/// :literal]`), and the record-side `broadcast_refresh_later` turbo-rails
/// mixes into every model.
fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            "  broadcasts_refreshes\n\n  validates :title, presence: true\n",
        )
        .edit(
            "app/models/comment.rb",
            "  validates :commenter, presence: true\n",
            "  broadcasts_refreshes_to :article\n  broadcasts_refreshes_to ->(comment) { [comment.article, :comments] }\n\n  validates :commenter, presence: true\n",
        )
        .write(
            "app/models/refresh_probe.rb",
            "class RefreshProbe\n  def self.ping(article)\n    article.broadcast_refresh_later\n  end\nend\n",
        )
}

#[test]
fn refresh_macros_check_without_errors() {
    let errors = app().check_errors();
    assert!(errors.is_empty(), "{errors:#?}");
}

/// A record's refresh stream is its `to_gid_param`, which only the Ruby
/// family's models define: every other target reports each declaration
/// and record-side call that streams to a record, instead of emitting a
/// call to a method its model does not have.
#[test]
fn record_streamed_refreshes_are_refused_outside_the_ruby_family() {
    let (_, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    for construct in ["broadcasts_refreshes", "broadcasts_refreshes_to", "broadcast_refresh_later"] {
        let refused = format!("{construct} not supported (rust)");
        assert!(errors.iter().any(|e| e.contains(&refused)), "no `{refused}` in {errors:#?}");
    }
    assert_eq!(
        errors.iter().filter(|e| e.contains("broadcasts_refreshes_to not supported (rust)")).count(),
        2,
        "{errors:#?}"
    );
}

/// A stream this can't name — a method that is not a `belongs_to` —
/// stays reported rather than broadcasting to the wrong stream.
#[test]
fn a_refresh_stream_that_is_not_an_association_stays_an_error() {
    let errors = emit_and_run::real_blog()
        .edit(
            "app/models/comment.rb",
            "  validates :commenter, presence: true\n",
            "  broadcasts_refreshes_to :feed\n\n  def feed\n    \"feed\"\n  end\n\n  validates :commenter, presence: true\n",
        )
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("broadcasts_refreshes_to")), "{errors:#?}");
}

/// The streams and markup turbo-rails 2.0.23 sends for each commit:
/// create → `model_name.plural`; update/destroy → the record's own
/// `to_gid_param`; the `_to` forms on every commit, a record streamable
/// named by its `to_gid_param` and joined to a literal with `:`.
#[test]
fn refresh_macros_broadcast_on_each_commit() {
    app()
        .run_ruby(
            r##"def refreshes
  Broadcasts.log.select { |e| e[:action] == :refresh }.map { |e| e[:stream] }
end

Broadcasts.reset_log!
article = Article.create!(title: "Hello", body: "A body long enough to pass validation.")
gid = article.to_gid_param
raise "create: #{refreshes.inspect}" unless refreshes == ["articles"]

Broadcasts.reset_log!
article.update!(title: "Hi")
raise "update: #{refreshes.inspect}" unless refreshes == [gid]

Broadcasts.reset_log!
comment = Comment.create!(article: article, commenter: "Ann", body: "Hello there")
raise "comment create: #{refreshes.sort.inspect}" unless refreshes.sort == [gid, "#{gid}:comments"].sort

Broadcasts.reset_log!
comment.destroy!
raise "comment destroy: #{refreshes.sort.inspect}" unless refreshes.sort == [gid, "#{gid}:comments"].sort

Broadcasts.reset_log!
RefreshProbe.ping(article)
raise "record-side: #{refreshes.inspect}" unless refreshes == [gid]

fragment = Broadcasts.render_fragment(action: :refresh, target: "", html: "")
raise "fragment: #{fragment}" unless fragment == %(<turbo-stream action="refresh"></turbo-stream>)

Broadcasts.reset_log!
article.destroy!
raise "destroy: #{refreshes.inspect}" unless refreshes == [gid]
puts "refresh broadcasts passed"
"##,
        )
        .assert_passes();
}
