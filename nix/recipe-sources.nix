# The source archives of every library recipe's default version, fetched as the recipe
# (tools/bindings/recipes/*.toml) pins them, so that `jacket dep fill` needs no network. A library its
# project publishes built is not built here, so it is left out.
{
  lib,
  fetchurl,
  linkFarm,
}:
let
  recipes = ../tools/bindings/recipes;
  names =
    builtins.filter (name: !((lib.importTOML (recipes + "/${name}.toml")).build or { } ? prebuilt))
      (
        map (lib.removeSuffix ".toml") (
          builtins.filter (lib.hasSuffix ".toml") (builtins.attrNames (builtins.readDir recipes))
        )
      );
  fetched =
    {
      name,
      version,
      pin,
    }:
    {
      inherit name version;
    }
    // (
      if pin ? files then
        {
          # The hash jacket files the folder under: that of the list of its files.
          sha256 = builtins.hashString "sha256" (
            lib.concatStrings (lib.mapAttrsToList (path: sha256: "${sha256}  ${path}\n") pin.files)
          );
          folder = linkFarm "${name}-${version}-files" (
            lib.mapAttrs (
              path: sha256:
              fetchurl {
                inherit sha256;
                url = lib.replaceStrings [ "{file}" ] [ path ] pin.url;
              }
            ) pin.files
          );
        }
      else
        {
          inherit (pin) sha256 root;
          archive = fetchurl { inherit (pin) url sha256; };
        }
    );
  # The archive of a recipe's default version, then those of its `[sources.<name>]` tables.
  sources =
    name:
    let
      recipe = lib.importTOML (recipes + "/${name}.toml");
      version = recipe.default;
      # A hash, or a table that can replace the url and the root of `[source]`.
      listed = recipe.versions.${version};
      own = if builtins.isString listed then { sha256 = listed; } else listed;
      # As jacket writes a version in a tag: curl's tags separate the numbers with `_`.
      written =
        if recipe.source ? separator then
          lib.replaceStrings [ "." ] [ recipe.source.separator ] version
        else
          version;
      tag = lib.replaceStrings [ "{version}" ] [ written ] recipe.source.tag;
      fill = lib.replaceStrings [ "{version}" "{numbers}" "{tag}" ] [ version written tag ];
      # The hash of an archive, or the files that stand in its place.
      hashes = lib.filterAttrs (
        key: _:
        lib.elem key [
          "sha256"
          "files"
        ]
      );
      extra =
        other:
        hashes other
        // {
          url = lib.replaceStrings [ "{version}" ] [ other.version ] other.url;
          root = lib.replaceStrings [ "{version}" ] [ other.version ] (other.root or "");
        };
    in
    map (pin: fetched { inherit name version pin; }) (
      [
        (
          hashes own
          // {
            url = fill (own.url or recipe.source.url);
            root = fill (own.root or recipe.source.root or "");
          }
        )
      ]
      ++ map extra (builtins.attrValues (recipe.sources or { }))
    );
in
{
  inherit names;
  sources = lib.concatMap sources names;
}
