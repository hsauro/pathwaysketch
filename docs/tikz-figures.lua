-- pandoc filter used when turning docs/manual.md into LaTeX.
-- A paragraph that holds only img/NAME.svg becomes \input{img/NAME.tikz}: the
-- same figure, drawn by PathwaySketch as TikZ. Wide figures shrink to the page.
-- HTML fold-outs: the <summary> text is kept as a caption, other tags dropped.
-- Tables get column widths so that their cells wrap.

function Para(p)
  if #p.content == 1 and p.content[1].t == "Image" then
    local name = p.content[1].src:match("^img/(.+)%.svg$")
    if name then
      return pandoc.RawBlock("latex",
        "\\begin{center}\\begin{adjustbox}{max width=\\linewidth}\\input{img/" .. name ..
        ".tikz}\\end{adjustbox}\\end{center}")
    end
  end
end

function RawBlock(b)
  if b.format == "html" then
    local summary = b.text:match("<summary>(.-)</summary>")
    if summary then
      return pandoc.Para({ pandoc.Emph({ pandoc.Str(summary .. ":") }) })
    end
    return {}
  end
end

-- Tables share the line width, so long cells wrap instead of running off the page.
function Table(t)
  local n = #t.colspecs
  for i, cs in ipairs(t.colspecs) do
    t.colspecs[i] = { cs[1], 0.98 / n }
  end
  return t
end
