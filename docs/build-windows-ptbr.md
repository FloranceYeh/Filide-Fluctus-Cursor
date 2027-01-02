# Build Windows x64 da edição PT-BR

Esta rota reproduz a compilação local GNU/MSVCRT do fork 2.7.3 sem instalar ferramentas no Windows, alterar o PATH global, modificar a conta GitHub ou executar o mecanismo global de cursores.

Use **PowerShell 7 ou superior**, Git, `tar.exe` (com ZIP, XZ e Zstandard) e uma unidade de desenvolvimento com alguns GB livres. Prefira uma raiz de checkout sem espaços no caminho para evitar limitações do GNU dlltool. Os downloads ocorrem somente quando é solicitado `-PrepareTools`; os crates do Cargo são resolvidos com o `Cargo.lock`. Ferramentas, caches e artefatos permanecem em `target/` e `dist/`, ambos ignorados pelo Git.

## Preparação e build

Na raiz de um checkout Git, execute:

```powershell
pwsh -NoProfile -File scripts/build-windows-ptbr.ps1 -PrepareTools -Mode Release
pwsh -NoProfile -File scripts/build-windows-ptbr.ps1 -Mode Format
pwsh -NoProfile -File scripts/build-windows-ptbr.ps1 -Mode Test
pwsh -NoProfile -File scripts/build-windows-ptbr.ps1 -Mode Lint
```

A preparação utiliza componentes portáteis oficiais do Rust e extrai somente ferramentas dentro de `target/build-tools`, conforme os manifestos dos componentes. Pode-se reaproveitar um Rust **1.101.0 x86_64-pc-windows-gnu** completo já instalado de modo portátil:

```powershell
pwsh -NoProfile -File scripts/build-windows-ptbr.ps1 -RustRoot 'C:\dev-tools\rust-1.101.0-x86_64-pc-windows-gnu' -PrepareTools -Mode Release
```

O caminho explicitamente fornecido nunca é modificado pelo script. O compilador é conferido pelo commit oficial. Caso a preparação seja interrompida e deixe uma pasta incompleta, o script para para inspeção em vez de excluir ou sobrescrever o toolchain.

### Versões e procedência

| Componente | Versão / arquitetura | Fonte |
|---|---|---|
| Rust (rustc, std, mingw, Cargo, rustfmt, Clippy) | 1.101.0, x86_64-pc-windows-gnu, commit `4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25` | [Distribuição oficial Rust](https://static.rust-lang.org/dist/) |
| MSYS2 Binutils | 2.47-6, mingw64 | [Pacote MSYS2](https://packages.msys2.org/packages/mingw-w64-x86_64-binutils) |
| MSYS2 Gettext Runtime | 1.0-2 | [Pacote MSYS2](https://packages.msys2.org/packages/mingw-w64-x86_64-gettext-runtime) |
| MSYS2 Zlib | 1.4-4 | [Pacote MSYS2](https://packages.msys2.org/packages/mingw-w64-x86_64-zlib) |
| MSYS2 Zstandard | 1.6.0-1 | [Pacote MSYS2](https://packages.msys2.org/packages/mingw-w64-x86_64-zstd) |
| MSYS2 Libiconv | 1.19.1-1 | [Pacote MSYS2](https://packages.msys2.org/packages/mingw-w64-x86_64-libiconv) |
| LLVM-MinGW | 20261215 MSVCRT x86_64 | [Release oficial](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261215) |

Os SHA-256 exatos de cada arquivo e os URLs de distribuição estão fixados em [scripts/build-windows-ptbr.ps1](../scripts/build-windows-ptbr.ps1). O script compara o SHA-256 antes de extrair arquivos baixados; no caso de falha, para sem executar o arquivo. As ferramentas MinGW complementam o Rust GNU portátil, que isoladamente não possui o assembler nem todas as bibliotecas de importação/resource compiler necessárias a este aplicativo Windows.

O linker é o GCC embarcado no Rust, com `-C link-self-contained=yes`, bibliotecas de importação do LLVM-MinGW MSVCRT e `-C dlltool=<GNU dlltool do MSYS2>`. O compilador de recursos é `llvm-windres` e o arquivador é `llvm-ar`. Esses parâmetros preservam a incorporação de ícone e manifesto do Windows. Não é necessário instalar MinGW ou Visual Studio globalmente. O script restaura as variáveis de ambiente do processo ao terminar.

O caminho `-PrepareTools` foi documentado para a reprodução em outro checkout a partir dos componentes oficiais; a validação inicial local reaproveitou o Rust portátil 1.101.0 existente e verificou/downloadou os arquivos MinGW complementares. Não é uma promessa de que todos os ambientes Windows terão os mesmos recursos gráficos.

## Empacotar depois do commit

A árvore de código precisa estar limpa. O build final deve exibir o SHA curto do commit em modo de diagnóstico, sem o sufixo `-dirty`.

```powershell
pwsh -NoProfile -File scripts/build-windows-ptbr.ps1 -RustRoot 'C:\dev-tools\rust-1.101.0-x86_64-pc-windows-gnu' -Mode Release -Package
```

Ou omita `-RustRoot` se usou a preparação padrão. O pacote fica em `dist/ptbr-<8 caracteres do commit>/Filide-Fluctus-Cursor-v<versão>-windows-x64.zip` e recebe um arquivo `.zip.sha256`. O script nunca sobrescreve pacotes de evidência previamente gerados. O ZIP contém o executável, configuração padrão, licenças GPL e OFL, avisos de dependências Windows, README, histórico PT-BR, documentação e script de build e `BUILD-INFO.txt` com a revisão do código e o hash do executável. Compare o hash do EXE extraído com o registrado antes de publicar.

Para o smoke test, extraia em uma pasta de teste independente; execute apenas `Filide-Fluctus-Cursor.exe --capabilities`. O resultado declara as capacidades Windows e não inicia o mecanismo de cursor. Testes de renderização das páginas são headless; para abrir configurações sem iniciar o mecanismo global, use a entrada `--gui --config <arquivo-de-teste>` com uma pasta de configuração própria. A alteração do cursor global, atalho físico, registro do Windows e bandeja real depende de teste interativo deliberado.

## Publicação

Os workflows upstream de [Release](../.github/workflows/release.yml), auto-tag e checks são preservados. O Release pode ser disparado por uma tag `v*` ou por `workflow_dispatch`, com opção `publish_release`. Para a publicação manual do pacote Windows local, confira o estado efetivo desse workflow no fork antes de criar a tag. Se estiver ativo e puder disparar uma publicação duplicada ou iniciar builds macOS/Arch que não foram validados nesta edição, desabilite temporariamente apenas o workflow Release, mediante autorização, e confirme sua reativação após a publicação. Não altere a configuração global de Actions. O pipeline upstream não empacota os novos avisos de licença desta localização; use o ZIP produzido pelo roteiro local e conferido antes da publicação. Uma futura execução da matriz requer validar os artefatos e seus avisos legais para as plataformas correspondentes.

O primeiro pacote desta edição é **Windows x64**, versão 2.7.3 baseada no upstream original. Publique o ZIP, seu SHA-256 e o código-fonte correspondente na mesma revisão/tag do fork, não no projeto upstream. Não publique os diretórios de ferramentas ou cache. O código-fonte e os respectivos avisos de licença devem permanecer disponíveis conforme a GPLv3 e as licenças das dependências.

O pacote produzido localmente não é assinado digitalmente. macOS e Linux/KDE não foram compilados ou testados fisicamente nesta edição. Os menus nativos desses sistemas foram localizados, mas permanecem em PT-BR; a seleção de idioma aplica-se à interface de configuração compartilhada. No Windows, a bandeja é inicializada em PT-BR nesta edição e não acompanha automaticamente a alternância do idioma da janela em tempo real (limitação do mecanismo nativo/estado de idioma já separado no upstream). Pacotes de terceiros e fontes de idioma externo continuam com seus próprios metadados.

Ver [avisos de terceiros Windows](../THIRD-PARTY-NOTICES-WINDOWS.txt), [licença das fontes Filide](../assets/fonts/LICENSE-OFL.txt) e [licença do projeto](../LICENSE).
