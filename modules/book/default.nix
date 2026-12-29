# ironstar's README and docs/ as a site of static files, made with mdBook.
{ lib, ... }:
let
  root = ../..;
  names = map (file: lib.removePrefix "${toString root}/" (toString file)) (lib.fileset.toList root);
  pages = lib.fileset.unions [
    (root + "/README.md")
    (lib.fileset.difference (root + "/docs") (root + "/docs/notes"))
  ];
in
{
  perSystem =
    { pkgs, self', ... }:
    let
      web = root + "/crates/ironstar/web";
      look = lib.fileset.toSource {
        root = web;
        fileset = lib.fileset.unions [
          (web + "/mark")
          (web + "/styles/look")
        ];
      };
      layOut = "${pkgs.python3Minimal.interpreter} ${./pages.py}";

      # The directory of an mdBook without its pages.
      frame =
        pkgs.runCommand "ironstar-book-frame"
          {
            nativeBuildInputs = [
              pkgs.mdbook
              pkgs.mdbook-mermaid
            ];
          }
          ''
            mkdir -p $out/theme/fonts $out/src
            cp ${./book.toml} $out/book.toml
            cp ${./diagrams.js} $out/diagrams.js
            touch $out/theme/{highlight,tomorrow-night,ayu-highlight}.css
            cp ${look}/mark/icon.svg $out/theme/favicon.svg
            cp ${look}/styles/look/fonts/* $out/theme/fonts/
            cat ${look}/styles/look/{faces,palette}.css ${./book.css} > $out/theme/fonts/fonts.css
            substituteInPlace $out/theme/fonts/fonts.css --replace-fail 'url("fonts/' 'url("'
            cp ${./head.hbs} $out/theme/head.hbs

            mkdir mermaid
            touch mermaid/book.toml
            mdbook-mermaid install mermaid
            cp mermaid/mermaid.min.js $out/src/
          '';
    in
    {
      packages.ironstar-book =
        pkgs.runCommand "ironstar-book"
          {
            src = lib.fileset.toSource {
              inherit root;
              fileset = lib.fileset.unions [
                pages
                (lib.fileset.fileFilter (file: file.hasExt "svg") (root + "/spec/flows"))
                (web + "/mark")
              ];
            };
            nativeBuildInputs = [ pkgs.mdbook ];
            passthru.serve = pkgs.writeShellApplication {
              name = "ironstar-book-serve";
              meta.description = "Serve the book of the ironstar in this directory, built again at each change";
              runtimeInputs = [
                pkgs.coreutils
                pkgs.mdbook
                pkgs.watchexec
              ];
              text = ''
                book=$(mktemp -d)
                trap 'kill 0' EXIT
                cp -R --no-preserve=mode ${frame}/. "$book"
                ${layOut} . "$book/src"
                watchexec --quiet --postpone --watch docs --watch README.md -- ${layOut} . "$book/src" &
                mdbook serve "$book" --port "''${1:-3001}"
              '';
            };
            meta.description = "ironstar's README and docs/ as a site of static files";
          }
          ''
            cp -R --no-preserve=mode ${frame} book
            ${layOut} $src book/src
            mdbook build book --dest-dir $PWD/built
            cp -R built/markdown/. built/html/
            cp -R built/html $out
          '';

      checks.ironstar-book =
        pkgs.runCommand "ironstar-book-check"
          {
            nativeBuildInputs = [
              # lychee does not start on Linux without certificates, even offline.
              pkgs.cacert
              pkgs.lychee
            ];
            book = self'.packages.ironstar-book;
            markdown = lib.fileset.toSource {
              inherit root;
              fileset = lib.fileset.fileFilter (file: file.hasExt "md") root;
            };
            # Of the other files a link needs only the names.
            names = lib.concatLines names;
            passAsFile = [ "names" ];
          }
          ''
            links() {
              lychee --offline --include-fragments --no-progress --root-dir "$1" "''${@:2}"
            }
            # A web server may refuse a symbolic link.
            whole() {
              local found
              found=$(find "$1" -type l)
              [ -z "$found" ] || { echo "symbolic link: $found" >&2; return 1; }
            }
            # No page loads anything from another server. mdBook's script asks
            # play.rust-lang.org on a page with code that a reader could run there.
            alone() {
              ! grep -rE '<(script|link|img|source|iframe)[^>]*(src|srcset|href)="(https?:)?//' --include='*.html' "$1" \
                && ! grep -rE '(url\(|@import) *"?(https?:)?//' --include='*.css' "$1" \
                && ! grep -rE 'class="[^"]*\bplayground\b' --include='*.html' "$1"
            }
            refuses() {
              if "$@" > said 2>&1; then
                echo "this passed with a planted fault: $*" >&2
                exit 1
              fi
              grep planted said
            }

            mkdir tree
            pushd tree
            tr '\n' '\0' < "$namesPath" > ../names
            xargs -0 dirname -z < ../names | sort -zu | xargs -0 mkdir -p
            xargs -0 touch < ../names
            popd
            cp -R --no-preserve=mode $markdown/. tree/
            sources=(tree/README.md tree/docs/*.md tree/docs/{concepts,guides,reference}/*.md)
            links $PWD/tree "''${sources[@]}"
            links $book "$book/**/*.html"

            whole $book
            alone $book

            cp -R --no-preserve=mode $book faulty
            echo '<a href="planted.html">x</a><a href="#planted">x</a>' >> faulty/decisions.html
            refuses links $PWD/faulty $PWD/faulty/decisions.html
            ln -s index.html faulty/planted.html
            refuses whole faulty
            for fault in '<script src="https://planted.example/x.js"></script>' '<pre class="playground">planted</pre>'; do
              cp --no-preserve=mode $book/decisions.html faulty/decisions.html
              echo "$fault" >> faulty/decisions.html
              refuses alone faulty
            done
            echo '[x](../crates/planted.rs)' >> tree/docs/decisions.md
            refuses links $PWD/tree tree/docs/decisions.md
            touch tree/docs/concepts/planted.md
            refuses ${layOut} tree laid-out
            touch $out
          '';
    };
}
