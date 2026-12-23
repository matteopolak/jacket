# The source archive of every library recipe's default version, fetched as the recipe
# (tools/bindings/recipes/*.toml) pins it, so that `jacket dep fill` needs no network.
{ lib, fetchurl }:
let
  recipes = ../tools/bindings/recipes;
  names = map (lib.removeSuffix ".toml") (
    builtins.filter (lib.hasSuffix ".toml") (builtins.attrNames (builtins.readDir recipes))
  );
  source =
    name:
    let
      recipe = lib.importTOML (recipes + "/${name}.toml");
      version = recipe.default;
      sha256 = recipe.versions.${version};
      # As jacket writes a version in a tag: curl's tags separate the numbers with `_`.
      written =
        if recipe.source ? separator then
          lib.replaceStrings [ "." ] [ recipe.source.separator ] version
        else
          version;
      tag = lib.replaceStrings [ "{version}" ] [ written ] recipe.source.tag;
      fill = lib.replaceStrings [ "{version}" "{tag}" ] [ written tag ];
    in
    {
      inherit name version sha256;
      root = fill recipe.source.root;
      archive = fetchurl {
        url = fill recipe.source.url;
        inherit sha256;
      };
    };
in
map source names
