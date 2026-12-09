//! turbo-rails' frame layout, `layouts/turbo_rails/frame`: the layout its
//! `Turbo::Frames::FrameRequest` picks for a frame request, which an app
//! can also name itself (`layout "turbo_rails/frame"`, `render layout:
//! "turbo_rails/frame"`). The gem ships the template under its own
//! `app/views`, which Rails' view paths reach as the engine's; the app's
//! `app/views` holds no copy, so naming it read as a missing template.
//!
//! Added only where a controller names it, the app has no template of its
//! own by that name, and `Gemfile.lock` resolves turbo-rails: read from the
//! installed gem when one is found, else turbo-rails 2.0's text.

use std::path::Path;

use crate::App;
use crate::dialect::{LayoutDecl, LayoutValue};
use crate::expr::{Expr, ExprNode, Literal};
use crate::vfs::Vfs;

const NAME: &str = "turbo_rails/frame";
const REL: &str = "layouts/turbo_rails/frame.html.erb";

/// turbo-rails 2.0.23's `app/views/layouts/turbo_rails/frame.html.erb`.
const TEMPLATE: &str = "<html>\n  <head>\n    <%= csrf_meta_tags %>\n    <%= yield :head %>\n  </head>\n  <body>\n    <%= yield %>\n  </body>\n</html>\n";

pub(super) fn add<V: Vfs + ?Sized>(vfs: &V, dir: &Path, app: &mut App) -> super::IngestResult<()> {
    let Some(lock) = app.gem_lock.as_ref() else { return Ok(()) };
    let Some(version) = lock.version_of("turbo-rails") else { return Ok(()) };
    if app.views.iter().any(|v| v.name.as_str() == "layouts/turbo_rails/frame" && v.format.as_str() == "html") {
        return Ok(());
    }
    if !app.controllers.iter().any(names_frame_layout) {
        return Ok(());
    }
    let roots = crate::i18n::gems::gem_roots(vfs, dir);
    let installed = crate::i18n::gems::installed_gem_locked(vfs, &roots, lock, "turbo-rails", version)
        .map(|gem| gem.join("app/views").join(REL));
    let (source, file) = match installed.as_ref().and_then(|path| vfs.read_to_string(path).ok().map(|s| (s, path))) {
        Some((source, path)) => (source, path.display().to_string()),
        None => (TEMPLATE.to_string(), format!("turbo-rails-{version}/app/views/{REL}")),
    };
    let view = super::view::ingest_template(&source, Path::new(REL), &file, super::view::ViewEngine::Erb.compile_fn())?;
    app.views.push(view);
    Ok(())
}

/// Whether the controller's `layout` call, or a `render layout:` in one of
/// its actions, names the frame layout.
fn names_frame_layout(controller: &crate::dialect::Controller) -> bool {
    if let LayoutDecl::Declared(call) = &controller.layout
        && matches!(&call.value, LayoutValue::Name { name } if is_frame(name.as_str()))
    {
        return true;
    }
    controller.actions().any(|action| renders_in_frame(&action.body))
}

fn is_frame(name: &str) -> bool {
    name.trim_start_matches('/').trim_start_matches("layouts/") == NAME
}

fn renders_in_frame(e: &Expr) -> bool {
    if let ExprNode::Hash { entries, .. } = &*e.node
        && entries.iter().any(|(k, v)| {
            matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "layout")
                && matches!(&*v.node, ExprNode::Lit { value: Literal::Str { value } } if is_frame(value))
        })
    {
        return true;
    }
    let mut found = false;
    e.node.for_each_child(&mut |c| found = found || renders_in_frame(c));
    found
}
