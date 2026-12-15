use super::*;

pub(crate) fn escape(text: &str) -> String {
    html_escape::encode_double_quoted_attribute(text).into_owned()
}

pub(crate) fn write_html(
    out: &Path,
    deck: &Deck,
    slides: &[Value],
    single_file: bool,
    narration: Option<&Value>,
) -> std::io::Result<()> {
    if single_file {
        return write_html_single(out, deck, slides, narration);
    }
    let title = escape(deck.title);
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>{title}</title><style>\
         body{{background:#0a0b0f;color:#eef0f6;font:16px/1.5 Inter,system-ui,sans-serif;margin:0 auto;max-width:1280px;padding:32px}}\
         h1{{font-size:20px;letter-spacing:.14em;text-transform:uppercase;color:#7c8cff}}\
         section{{margin:48px 0;border-top:1px solid #20242e;padding-top:24px}}\
         h2{{font-size:14px;font-weight:500;color:#9aa2b4}}\
         img{{width:100%;height:auto;border-radius:8px;border:1px solid #20242e}}\
         .notes{{color:#9aa2b4;font-size:14px;border-left:3px solid #7c8cff;padding-left:12px}}\
         </style></head><body><h1>{title}</h1>\n"
    );
    for entry in slides {
        let id = escape(entry["id"].as_str().unwrap_or("slide"));
        let index = entry["index"].as_u64().unwrap_or(0);
        let caption = escape(entry["title"].as_str().unwrap_or(""));
        let png = Path::new(entry["png"].as_str().unwrap_or(""))
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        html.push_str(&format!(
            "<section id=\"{id}\"><h2>{index:02} · {id} · {caption}</h2>\
             <img src=\"{png}\" alt=\"{caption}\">"
        ));
        let notes = entry["notes"].as_str().unwrap_or("");
        if !notes.is_empty() {
            html.push_str(&format!("<p class=\"notes\">{}</p>", escape(notes)));
        }
        html.push_str("</section>\n");
    }
    html.push_str("</body></html>\n");
    std::fs::write(out.join("index.html"), html)
}

pub(crate) fn write_html_single(
    out: &Path,
    deck: &Deck,
    slides: &[Value],
    narration: Option<&Value>,
) -> std::io::Result<()> {
    use base64::Engine as _;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let title = escape(deck.title);
    let narration_slides = narration
        .and_then(|value| value["slides"].as_array())
        .cloned()
        .unwrap_or_default();
    let css = r#"
:root{color-scheme:dark}*{box-sizing:border-box}html,body{margin:0;height:100%}
body{background:#08090c;color:#eef0f6;font:15px/1.5 Inter,system-ui,sans-serif;overflow:hidden}
#stage{display:grid;place-items:center;height:calc(100vh - 48px);padding:18px}
.slide{display:none;width:100%;height:100%;place-items:center;position:relative}
.slide.active{display:grid}
.slide img{max-width:100%;max-height:100%;width:auto;height:auto;border-radius:10px;border:1px solid #20242e;box-shadow:0 18px 60px rgba(0,0,0,.45)}
.slide .notes{position:absolute;left:4%;right:4%;bottom:18px;max-height:32%;overflow:auto;background:rgba(10,11,15,.92);border:1px solid #2a2f3c;border-left:3px solid #7c8cff;border-radius:8px;padding:12px 16px;font-size:14px;color:#c9cfdd;display:none}
.slide.show-notes .notes{display:block}
#hud{position:fixed;left:0;right:0;bottom:0;height:48px;display:flex;align-items:center;justify-content:space-between;padding:0 22px;color:#8d96aa;font-size:13px;background:#0b0d12;border-top:1px solid #1b1f29}
#hud strong{color:#eef0f6;font-variant-numeric:tabular-nums}
#overview{position:fixed;inset:0;background:rgba(5,6,9,.96);z-index:20;padding:32px 5vw;overflow:auto;display:none}
#overview.open{display:block}
#overview h1{font-size:15px;letter-spacing:.16em;text-transform:uppercase;color:#7c8cff;text-align:center;margin:0 0 22px}
#grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:16px;max-width:1400px;margin:0 auto}
#grid button{display:flex;align-items:center;gap:12px;background:#10131a;color:#dfe4f0;border:1px solid #232837;border-radius:12px;padding:10px;text-align:left;cursor:pointer;font:inherit}
#grid button.active{border-color:#7c8cff;box-shadow:0 0 0 1px #7c8cff}
#grid img{width:112px;height:63px;object-fit:cover;border-radius:6px;border:1px solid #232837;background:#000}
#grid span{display:block;font-size:12px;color:#8d96aa;margin-top:2px}
.narration{position:absolute;right:12px;top:12px;opacity:.85}
"#;
    let js = r#"
(function(){
  var slides = Array.prototype.slice.call(document.querySelectorAll('.slide'));
  var overview = document.getElementById('overview');
  var grid = document.getElementById('grid');
  var counter = document.getElementById('counter');
  var idx = 0;
  var overviewOpen = false;
  function show(n){
    idx = (n + slides.length) % slides.length;
    slides.forEach(function(s,k){
      s.classList.toggle('active', k === idx);
      var a = s.querySelector('audio');
      if (a) { if (k === idx) { a.play().catch(function(){}); } else { a.pause(); } }
    });
    counter.textContent = String(idx + 1).padStart(2,'0') + ' / ' + String(slides.length).padStart(2,'0');
    Array.prototype.forEach.call(grid.children, function(b,k){ b.classList.toggle('active', k === idx); });
  }
  function buildOverview(){
    slides.forEach(function(s,k){
      var b = document.createElement('button');
      b.type = 'button';
      b.innerHTML = '<img alt="" src="' + s.querySelector('img').src + '">';
      var wrap = document.createElement('div');
      var title = document.createElement('b');
      title.textContent = String(k+1).padStart(2,'0') + ' · ' + (s.getAttribute('data-title') || '');
      var id = document.createElement('span');
      id.textContent = s.getAttribute('data-id') || '';
      wrap.appendChild(title); wrap.appendChild(id); b.appendChild(wrap);
      b.addEventListener('click', function(){ show(k); toggleOverview(false); });
      grid.appendChild(b);
    });
  }
  function toggleOverview(open){
    overviewOpen = open;
    overview.classList.toggle('open', open);
  }
  buildOverview();
  show(0);
  document.addEventListener('keydown', function(e){
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown' || e.key === 'PageDown' || e.key === ' ' || e.key === 'Enter') { e.preventDefault(); show(idx + 1); }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp' || e.key === 'PageUp' || e.key === 'Backspace') { e.preventDefault(); show(idx - 1); }
    else if (e.key === 'Home') { e.preventDefault(); show(0); }
    else if (e.key === 'End') { e.preventDefault(); show(slides.length - 1); }
    else if (e.key === 'o' || e.key === 'O') { e.preventDefault(); toggleOverview(!overviewOpen); }
    else if (e.key === 'Escape') { toggleOverview(false); }
    else if (e.key === 'n' || e.key === 'N') { e.preventDefault(); slides[idx].classList.toggle('show-notes'); }
    else if (e.key === 'f' || e.key === 'F') { if (document.documentElement.requestFullscreen) { document.documentElement.requestFullscreen().catch(function(){}); } }
  });
})();
"#;
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title}</title><style>{css}</style></head><body>\
         <main id=\"stage\">\n"
    );
    for entry in slides {
        let id = escape(entry["id"].as_str().unwrap_or("slide"));
        let index = entry["index"].as_u64().unwrap_or(0);
        let caption = escape(entry["title"].as_str().unwrap_or(""));
        let notes = entry["notes"].as_str().unwrap_or("");
        let png_path = Path::new(entry["png"].as_str().unwrap_or(""));
        let png_bytes = std::fs::read(png_path)?;
        let png_uri = format!("data:image/png;base64,{}", encode(&png_bytes));
        html.push_str(&format!(
            "<section class=\"slide\" id=\"slide-{id}\" data-id=\"{id}\" data-title=\"{caption}\">\
             <img src=\"{png_uri}\" alt=\"{caption}\">"
        ));
        if let Some(meta) = narration_slides
            .iter()
            .find(|item| item["index"].as_u64() == Some(index))
        {
            if let Some(audio) = meta["audio"].as_str() {
                let audio_path = out.join(audio);
                if let Ok(bytes) = std::fs::read(&audio_path) {
                    html.push_str(&format!(
                        "<audio class=\"narration\" controls preload=\"none\" src=\"data:audio/wav;base64,{}\"></audio>",
                        encode(&bytes)
                    ));
                }
            }
        }
        if !notes.is_empty() {
            html.push_str(&format!("<aside class=\"notes\">{}</aside>", escape(notes)));
        }
        html.push_str("</section>\n");
    }
    html.push_str(&format!(
        "</main><div id=\"overview\"><h1>{title}</h1><div id=\"grid\"></div></div>\
         <div id=\"hud\"><span><strong id=\"counter\">01</strong> · Arrows navigate · O overview · N notes · F fullscreen</span>\
         <span>{title}</span></div><script>{js}</script></body></html>\n"
    ));
    std::fs::write(out.join("index.html"), html)
}
