# Motor de Navegador em Rust para Windows 7 SP1 (`motor-rust`)

Motor próprio de navegador web escrito em **Rust** (licença MIT, sem patches de terceiros sem licença), compatível com **Windows 7 SP1 (64 bits)**, projetado para substituir o pacote do Supermium (`chrome.exe` + `chrome_elf.dll` + `chrome.dll`) junto à casca `Navegador.exe` do repositório `navegador-win7`.

## Arquitetura

- `crates/motor_core`: núcleo multiplataforma do motor.
  - `dom.rs`: árvore DOM em arena com parser HTML5 (`html5ever`) para documentos e fragmentos.
  - `css.rs`: folha UA padrão, seletores indexados (`#id`, `.classe`, tag, combinadores, pseudo-classes), cascata, herança, variáveis CSS e `@media`.
  - `layout.rs`: layout híbrido com `taffy` (Block, Flexbox e Grid), tabelas com auto-colunas, fluxo inline, `position: sticky/fixed` e hit-testing.
  - `pintura.rs`: display list com viewport culling, camadas `sticky/fixed`, controles de formulário e decodificação de imagens (`png`/`jpeg`/`gif`/`bmp`/`ico`).
  - `js.rs`: runtime JavaScript (`boa_engine =0.20.0`) com protótipo compartilhado de elementos, eventos DOM, timers, `navigator.clipboard`, `execCommand("copy")`, `Blob`, `URL.createObjectURL`, `localStorage`/`sessionStorage`, `fetch` e `XMLHttpRequest`.
  - `rede.rs`: cliente HTTP/HTTPS (`ureq =2.12.1` + `rustls`/`ring` + `webpki-roots`), `CookieJar` persistido em JSON, `file:///`, `data:` e `blob:`, com fallback Windows-1252.
- `crates/chrome_elf`: `chrome_elf.dll` mínima compatível com Windows 7 SP1.
- `crates/chrome_dll`: `chrome.dll` com janela Win32 classe `Chrome_WidgetWin_1`, renderização GDI com double-buffer DIB e cache de `HFONT`, coordenador de instância única via `CreateMutexW` + `HWND_MESSAGE` + `WM_COPYDATA` (sem portas TCP/UDP escutando), `OpenClipboard(hwnd)` gravando `CF_HTML` + `CF_UNICODETEXT` e downloads atômicos.
- `crates/chrome_exe`: carregador fino (`windows_subsystem = "windows"`) que carrega `chrome_elf.dll` e `chrome.dll` e executa `MotorExecutar()`.

## Compatibilidade Windows 7 SP1

As dependências foram fixadas para evitar importações de APIs do Windows 8+ (como `bcryptprimitives.dll!ProcessPrng` ou `combase.dll!CoTaskMemFree`):

- `boa_engine = "=0.20.0"` (`getrandom 0.2` → `bcrypt.dll!BCryptGenRandom`).
- `ureq = "=2.12.1"` com `rustls` + `ring` (`advapi32.dll!SystemFunction036`).
- `CoTaskMemFree` ligado explicitamente a `ole32.dll`.
- Subsistema `6.01`, ASLR (`DYNAMICBASE`) e DEP (`NXCOMPAT`) configurados nos `build.rs` (compatível com `forca_realocacao.py`).
- Binários gerados (release x64): `chrome.exe` (~257 KB), `chrome_elf.dll` (~245 KB) e `chrome.dll` (~6,9 MB, contra ~232 MB do Supermium), importando apenas `kernel32`, `ntdll`, `msvcrt`, `user32`, `gdi32`, `advapi32`, `bcrypt`, `ole32`, `shell32` e `ws2_32`.
- Nota sobre `confere_importacoes.py`: `apis_pos_win7.txt` marca funções clássicas do Winsock2 (`ws2_32.dll!WSAStartup`, `recv`, `send`, `getaddrinfo`, etc., presentes desde o Windows XP/7) como `8.1`; o workflow filtra apenas `ws2_32.dll!` e falha em qualquer outra importação pós-Win7.

## Compilar e testar

```bash
# Testes de unidade e integração (inclui agenda.html, Gerador_teste.html e servidor HTTP com cookies/fetch/grid)
cargo test --workspace

# Compilar para Windows 7 x64 (Linux com MinGW)
rustup toolchain install nightly --profile minimal --component rust-src
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo +nightly build --release --workspace --target x86_64-win7-windows-gnu -Zbuild-std=std,panic_abort

# Compilar para Windows 7 x64 (Windows com MSVC, como no medir.yml)
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo +nightly build --release --workspace --target x86_64-win7-windows-msvc -Zbuild-std=std,panic_abort
```

O workflow [`.github/workflows/medir.yml`](.github/workflows/medir.yml) compila este motor em `windows-2022`, valida as importações PE64 via `confere_importacoes.py` e executa `fumaca_motor.ps1` lado a lado contra o Supermium de fábrica.
