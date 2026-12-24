-- pandoc filter for the web page version of the manual: links to files in the
-- repository (such as ../README.md) point to GitHub instead.
function Link(l)
  local rest = l.target:match("^%.%./README%.md(.*)$")
  if rest then
    l.target = "https://github.com/hsauro/pathwaysketch" .. rest
  end
  return l
end
