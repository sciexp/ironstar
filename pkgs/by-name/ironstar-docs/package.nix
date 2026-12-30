{
  inputs,
  lib,
  nixfmt,
  nodejs-slim,
  stdenv,
  jq,
  cacert,
  autoPatchelfHook,
  playwright-browsers-nixpkgs,
  ...
}:
let
  bun2nix = inputs.bun2nix.packages.${stdenv.system}.default;

  # Linux nix-build sandbox rejects the prebuilt @cloudflare/workerd-linux-64
  # glibc ELF (PT_INTERP=/lib64/ld-linux-x86-64.so.2 is absent). Rewrite
  # PT_INTERP + RUNPATH against stdenv glibc + libstdc++. Both `astro build`
  # (via @cloudflare/vite-plugin loading miniflare) and `astro preview`
  # (miniflare's webServer) spawn this binary.
  patchBundledWorkerd = lib.optionalString stdenv.hostPlatform.isLinux ''
    shopt -s nullglob
    for binary in node_modules/.bun/@cloudflare+workerd-linux-64@*/node_modules/@cloudflare/workerd-linux-64/bin/workerd; do
      # bun's isolated linker leaves files r-xr-xr-x; patchelf needs u+w.
      chmod u+w "$binary"
      autoPatchelf "$binary"
    done
  '';
in
stdenv.mkDerivation (finalAttrs: {
  pname = "ironstar-docs";
  version = "0.0.0-development";

  src = lib.fileset.toSource {
    root = ../../..;
    fileset = lib.fileset.unions [
      ../../../package.json
      ../../../bun.lock
      ../../../tsconfig.json
      ../../../packages/docs
    ];
  };

  nativeBuildInputs = [
    bun2nix.hook
    nodejs-slim
    jq
  ]
  ++ lib.optionals stdenv.hostPlatform.isLinux [ autoPatchelfHook ];

  buildInputs = lib.optionals stdenv.hostPlatform.isLinux [ stdenv.cc.cc.lib ];

  # Patch the bundled workerd binary manually in buildPhase; $out has no ELFs.
  dontAutoPatchelf = true;

  bunDeps = bun2nix.fetchBunDeps {
    bunNix = ../../../bun.nix;
  };
  prePatch = import ../../../modules/web/_bun-nix-fits.nix {
    inherit lib bun2nix nixfmt;
    bunNix = ../../../bun.nix;
  };

  dontUseBunBuild = true;
  dontUseBunInstall = true;

  # Skip miniflare's external fetch to workers.cloudflare.com/cf.json during
  # astro build. The placeholder that it falls back to is sufficient for the
  # prerender pass. This also avoids a TLS warning in hermetic sandbox builds,
  # which have no CA bundle.
  env.CLOUDFLARE_CF_FETCH_ENABLED = "false";

  buildPhase = ''
    runHook preBuild
    ${patchBundledWorkerd}
    cd packages/docs
    # Run astro with node, not bun. Bun's incomplete `ws` shim makes the module
    # initialization of @cloudflare/vite-plugin hang in the nix build. There a
    # cold cache triggers a branch that emits warnings; the warm cache of a host
    # skips it.
    node ./node_modules/.bin/astro build
    cd ../..
    runHook postBuild
  '';

  # Install the output of the @astrojs/cloudflare adapter verbatim: the browser
  # tests serve it with the config that the adapter writes,
  # dist/client/wrangler.json. The source wrangler.jsonc is kept beside it for
  # reference. Its main field is a module specifier that is resolved at build time.
  installPhase = ''
    runHook preInstall
    mkdir -p $out
    cp -R packages/docs/dist $out/dist
    cp -R packages/docs/.wrangler $out/.wrangler
    cp packages/docs/wrangler.jsonc $out/wrangler.jsonc
    # Reproducibility: rewrite sandbox-specific absolute paths in the emitted
    # wrangler.json to stable relative values. These fields are never dereferenced
    # downstream, because wrangler.unstable_readConfig derives them again from the
    # path of the file it is given. But without the build-time
    # /nix/var/nix/builds/... strings the output is bit-identical across rebuilds.
    jq '.configPath = "./wrangler.jsonc" | .userConfigPath = "./wrangler.jsonc"' \
      $out/dist/client/wrangler.json > $out/dist/client/wrangler.json.tmp
    mv $out/dist/client/wrangler.json.tmp $out/dist/client/wrangler.json
    runHook postInstall
  '';

  passthru.tests.unit = stdenv.mkDerivation {
    pname = "ironstar-docs-unit";
    version = finalAttrs.version;
    inherit (finalAttrs) src;

    nativeBuildInputs = [
      bun2nix.hook
      nodejs-slim
    ];

    inherit (finalAttrs) bunDeps prePatch;
    dontUseBunBuild = true;
    dontUseBunInstall = true;
    dontRunLifecycleScripts = true;

    buildPhase = ''
      runHook preBuild
      cd packages/docs
      # Not by bun, on which Cloudflare's plugin fails.
      node ./node_modules/.bin/vitest run
      cd ../..
      runHook postBuild
    '';

    installPhase = ''
      touch $out
    '';

    meta = {
      description = "Vitest unit tests for ironstar-docs";
    };
  };

  passthru.tests.e2e = stdenv.mkDerivation {
    pname = "ironstar-docs-e2e";
    version = finalAttrs.version;
    inherit (finalAttrs) src;

    # Cloudflare's workerd does not start where there are no root certificates.
    nativeBuildInputs = [
      bun2nix.hook
      cacert
      nodejs-slim
    ]
    ++ lib.optionals stdenv.hostPlatform.isLinux [ autoPatchelfHook ];

    buildInputs = lib.optionals stdenv.hostPlatform.isLinux [ stdenv.cc.cc.lib ];

    dontAutoPatchelf = true;

    inherit (finalAttrs) bunDeps prePatch;
    dontUseBunBuild = true;
    dontUseBunInstall = true;
    dontRunLifecycleScripts = true;
    __darwinAllowLocalNetworking = true;

    env = {
      CI = "true";
      CLOUDFLARE_CF_FETCH_ENABLED = "false";
      PLAYWRIGHT_BROWSERS_PATH = "${playwright-browsers-nixpkgs}";
      PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";
      PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";
    };

    buildPhase = ''
      runHook preBuild
      ${patchBundledWorkerd}
      # Provide the pre-built CF Worker bundle for the CI webServer (astro preview →
      # miniflare/workerd). finalPackage has a nested layout: dist/client/,
      # .wrangler/ and wrangler.jsonc. The command astro preview reads
      # .wrangler/deploy/config.json to locate dist/client/wrangler.json, via
      # getWorkerConfigs() of @cloudflare/vite-plugin.
      mkdir -p packages/docs
      cp -r ${finalAttrs.finalPackage}/dist packages/docs/dist
      cp -r ${finalAttrs.finalPackage}/.wrangler packages/docs/.wrangler
      chmod -R u+w packages/docs/dist packages/docs/.wrangler

      cd packages/docs
      # Run Playwright via node, because the IPC of bun's child_process.fork() is
      # incompatible with Playwright's worker model.
      # CI=true: chromium-only projects, playwright manages webServer lifecycle via
      # playwright.config webServer command (astro preview).
      ${nodejs-slim}/bin/node ./node_modules/@playwright/test/cli.js test
      cd ../..
      runHook postBuild
    '';

    installPhase = ''
      touch $out
    '';

    meta = {
      description = "Playwright E2E tests for ironstar-docs";
    };
  };

  meta = {
    description = "Ironstar documentation site built with Astro Starlight";
    license = lib.licenses.asl20;
  };
})
