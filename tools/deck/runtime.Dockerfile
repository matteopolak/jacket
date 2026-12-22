# Steam Linux Runtime 4.0 as Valve publishes it, which native games for the Steam Deck run in. The
# only addition is Mesa's software Vulkan driver, in the place of the GPU driver Steam brings from
# the host. Valve's repository is taken out of the package sources: nothing is taken from it.
FROM registry.gitlab.steamos.cloud/steamrt/steamrt4/platform@sha256:4233e09175db164b2e28e5437e8f7d393480dac144169c7253e4f4551e0e2a78
RUN find /etc/apt -name '*.list' -o -name '*.sources' | xargs grep -l repo.steampowered | xargs sed -i '/repo.steampowered/d' \
 && apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends mesa-vulkan-drivers
