# The working notes, the archived changes and .github/deprecated are records of
# their time and are not scanned.
{
  justfile = {
    root = ../..;
    scan = [
      ".github/workflows"
      "docs/notes/architecture/infrastructure/development-workflow.md"
      "docs/notes/reference"
      "crates"
      "modules"
      "openspec/specs"
      "packages/docs"
      "playwright.config.ts"
      "scripts"
      "spec"
      "vars/README.md"
      "web-components/datastar.ts"
    ];
  };
}
