//! `#load` and `#import` links.
use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use jaic::ast::ImportSource;
use jaic::project::{DirectiveLink as Link, LinkSource};
use jaic::sema::{FileSystem, Libraries, Options};

use super::OpenFiles;
use crate::analysis::Span;
use crate::session::Session;
use crate::{DocumentUri, Error, Location, Range};

impl Session {
    // `#load` / `#import` links

    /// The file a `#load` or `#import` of `uri` brings in, resolved as the compiler does:
    /// `#load` relative to the loading file; a module in `modules/` next to the file, then on
    /// the import path (`Name.jai` before `Name/module.jai`), then among the libraries jacket builds; `,file` and
    /// `,dir` relative to the file. Open documents count as files.
    pub(crate) fn link_target(&self, uri: &DocumentUri, link: &Link) -> Option<DocumentUri> {
        self.link_target_with_options(uri, link, &OnceCell::new())
    }

    fn link_target_with_options(
        &self,
        uri: &DocumentUri,
        link: &Link,
        options: &OnceCell<Option<Options>>,
    ) -> Option<DocumentUri> {
        let files = OpenFiles {
            session: self,
        };
        let path = match &link.source {
            LinkSource::Load(path) => PathBuf::from(uri.load(path).ok()?.path()),
            LinkSource::Import(source) => {
                let options = options
                    .get_or_init(|| self.options_for(&PathBuf::from(self.root(uri).path())))
                    .as_ref()?;
                let dir = Path::new(uri.path()).parent()?;

                jaic::sema::import_entry(
                    &files,
                    &options.import_paths,
                    &options.package_imports,
                    source,
                    dir,
                )
                .or_else(|| match source {
                    ImportSource::Module(name) => Libraries::new(options).find(&files, name, dir),
                    _ => None,
                })?
            }
        };

        if !files.is_file(&path) {
            return None;
        }

        let path = jaic::paths::file_identity(&*self.environment.fs, &path);
        self.client_uri(&path)
    }

    /// Each `#load` / `#import` string of the document with the file it brings in.
    pub fn document_links(&self, uri: &DocumentUri) -> Result<Vec<(Range, String)>, Error> {
        self.document(uri)?;
        let links = self
            .analysis_for(uri)
            .expect("opened document has analysis")
            .links
            .clone();
        // All links share the same program and options during this request. Keep them
        // only for this call, so edits and watched-file changes need no invalidation.
        let options = OnceCell::new();
        let mut out: Vec<(Range, String)> = links
            .iter()
            .filter_map(|link| {
                let target = self.link_target_with_options(uri, link, &options)?;

                Some((
                    self.range_of(uri, Span::new(link.string.start, link.string.end))?,
                    target.as_str().to_string(),
                ))
            })
            .collect();

        out.extend(self.doc_comment_links(uri));
        Ok(out)
    }

    /// Definition of a `#load` / `#import` directive or its string: the start of the file.
    pub(crate) fn link_definition(&self, uri: &DocumentUri, byte: usize) -> Option<Location> {
        let link = self
            .analysis_for(uri)?
            .links
            .iter()
            .find(|l| l.directive.start <= byte && byte <= l.directive.end)?;
        let target = self.link_target(uri, link)?;

        Some(Location {
            uri: target.as_str().into(),
            range: Range::default(),
        })
    }
}
