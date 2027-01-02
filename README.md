# Filide Fluctus Cursor

**Português do Brasil (PT-BR)** | [English](README.en.md) | [简体中文](README.zh-CN.md)

![Filide Fluctus Cursor](assets/promo/hero-banner.png)

Este é o **fork PT-BR** do [Filide Fluctus Cursor original](https://github.com/FloranceYeh/Filide-Fluctus-Cursor), desenvolvido por FloranceYeh e colaboradores. A edição de AdrianoHG adiciona o português brasileiro como idioma padrão, preservando o mecanismo original, os idiomas anteriores, os recursos e a licença. Não é uma versão oficial do projeto original.

O **Fluctus Cursor** dá vida aos cursores vetoriais do [Filide Cursor](https://github.com/FloranceYeh/Filide-Cursor) enquanto você interage com a área de trabalho. O ponteiro pode acompanhar a direção do movimento, inclinar, esticar, deformar e alternar suavemente entre os formatos. Cliques, pressões prolongadas e rolagem também podem ser animados. Os efeitos podem ser visualizados e ajustados diretamente nas configurações.

## Download e uso no Windows

1. Abra a página [Releases deste fork](https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases).
2. Baixe o arquivo `Filide-Fluctus-Cursor-v<versão>-windows-x64.zip` e o correspondente `.zip.sha256`.
3. Verifique o SHA-256 antes de extrair. No PowerShell, use `Get-FileHash -Algorithm SHA256 .\nome-do-arquivo.zip` e compare com o arquivo de verificação.
4. Extraia para uma pasta de sua escolha e execute `Filide-Fluctus-Cursor.exe`. O aplicativo usa a bandeja do sistema para abrir configurações e controlar o cursor dinâmico. Para abrir apenas as configurações, use `Filide-Fluctus-Cursor.exe --gui`.

O cursor dinâmico é um recurso que atua globalmente na área de trabalho. Para encerrá-lo, escolha **Sair e restaurar cursor** no menu da bandeja. Se você já tem a versão original instalada, encerre-a antes de iniciar este fork; não execute duas instâncias do mecanismo de cursor simultaneamente.

O português do Brasil é usado em novas configurações. Se você mantém uma configuração anterior em outro idioma, alterne o idioma pelo botão na parte superior da tela de configurações (PT-BR / EN / chinês simplificado). Os pacotes da comunidade podem conter metadados próprios em outros idiomas.

## Prévia

![Animações de movimento](assets/promo/move-animation-demo.gif)

![Animações de clique](assets/promo/click-animation-demo.gif)

![Transformação de formatos](assets/promo/motion-morph-demo.gif)

As prévias são do projeto original e ilustram seus recursos; imagens e vídeos históricos não foram alterados.

## Principais recursos

- **Tema e pacotes:** 30 formatos de cursor em variantes claras e escuras, cor-base dinâmica baseada em Material Design 3, tamanho global e opção de sincronizar o cursor estático de fallback.
- **Pacotes de cursores (.ffcpack):** carregue e combine pacotes em camadas. O pacote padrão Filide Cursor permanece como base. Pacotes compatíveis podem inverter os traçados em tempo real de acordo com o fundo (Windows).
- **Movimento (.ffmpack):** configure inércia, deformação, direção, curvas de resposta e animação de troca entre os formatos. O pacote Fluctus Motion é integrado; Fluctus Extra oferece movimentos adicionais.
- **Eventos:** ajustes independentes para clique esquerdo, direito e central, clique duplo, pressão prolongada, rolagem, estados de contexto e localizador de ponteiro ao agitar o mouse.
- **Acessórios (.ffapack):** sobreposições vetoriais com camadas anterior e posterior, âncora, posição, transição e rotação. O exemplo System HUD inclui relógio, estado de bateria, uso de CPU/memória e indicador de IME.
- **Prévia ao vivo:** teste e personalize os efeitos sem mudar o cursor global. Visualize formas, arraste ou clique na área de prévia e exiba a mira do ponto ativo se necessário.
- **Identificadores:** capture formatos de cursor de aplicativos de terceiros e mapeie-os para os formatos de sua preferência, com captura em 3 segundos e registro por 15 segundos com deduplicação. No Windows e macOS, a captura registra o cursor, não a tela.
- **Comunidade:** navegue, visualize e instale pacotes de [Fluctus Community Packs](https://github.com/FloranceYeh/Fluctus-Community-Packs). Importações locais e downloads preservam as validações originais do formato, compatibilidade e verificação SHA-256.
- **Integração com o sistema:** controles de bandeja no Windows, atalhos globais, suporte a múltiplos monitores e DPI, comportamento de fallback em tela cheia e janelas de privilégios elevados. O aplicativo conserva a configuração original e utiliza um mecanismo de recuperação no Windows.
- **Atualizações:** a verificação de novas versões e o atualizador usam exclusivamente o [repositório deste fork](https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases) para não substituir a edição em português pela versão do projeto original. São mantidas as verificações SHA-256 e de formato do pacote.

### Compatibilidade com acesso remoto (Windows)

Em **Desempenho > Compatibilidade com controle remoto**, escolha:

- **Permitir captura (recomendado):** durante RDP ou entrada contínua de ponteiro injetada (Sunshine, UU Remote, ToDesk, Sunlogin, RustDesk, Parsec), permite temporariamente capturar o cursor animado para que o usuário remoto o veja. Restaura a exclusão de captura ao retomar o movimento local.
- **Alternar para cursor estático:** usa temporariamente o cursor estático para renderização remota de baixa latência.
- **Desativado:** segue estritamente a opção de ocultar o cursor em capturas e gravações.

Fora do RDP a detecção é heurística; compartilhamento de tela sem controle remoto pode não acioná-la.

### Plataformas

- **Windows x64:** mecanismo de cursor global completo.
- **macOS:** mecanismo de barra de menus com cursor dinâmico. O projeto original usa pacote Universal 2 e assinatura ad-hoc, sem notarização da Apple.
- **Linux:** interface compartilhada, gerenciamento de pacotes e prévia; a rota global KDE Plasma 6 Wayland depende do plugin de efeito KWin, de um processo de mecanismo separado e da bandeja KDE. O projeto original fornece empacotamento Arch Linux. Outras sessões Linux ainda não oferecem mecanismo global.

As funcionalidades são herdadas do projeto original. Esta primeira localização é preparada e validada para Windows; a compilação e os comportamentos nativos de macOS e Linux precisam ser validados nos seus respectivos sistemas.

## Atalhos e bandeja

| Ação | Windows (padrão) | macOS (padrão) |
|---|---|---|
| Pausar / retomar o cursor dinâmico | `Ctrl + Alt + M` | `Control + Option + M` |
| Capturar cursor atual | Sem atalho | `Control + Option + C` |
| Alternar ocultação em capturas/gravações | Sem atalho | Não disponível |

No Windows, um clique duplo no ícone da bandeja abre ou restaura as configurações. O menu aberto com o botão direito inclui início automático, modo administrador, alternância de tema e encerramento com restauração do cursor. Em Desempenho, personalize os atalhos e as associações de arquivos conforme sua preferência.

## Pacotes da comunidade

Importe `.ffcpack`, `.ffmpack` e `.ffapack` arrastando o arquivo para a janela de configurações, usando o seletor de arquivos ou executando `--gui --import <arquivo>`. Quando as associações do Windows estiverem habilitadas, um clique duplo no pacote o importa.

As orientações de criação e envio de pacotes (em inglês ou chinês) continuam no [projeto de pacotes da comunidade](https://github.com/FloranceYeh/Fluctus-Community-Packs). A publicação de pacotes é uma ação voluntária e continua independente deste fork.

## Compilação e testes

O projeto usa [Rust stable](rust-toolchain.toml). No Windows, use uma cadeia Rust/MSVC ou Rust/GNU completa; o empacotamento de recursos do Windows requer as ferramentas auxiliares correspondentes. Execute da raiz:

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked -p filide-fluctus-cursor
```

A edição PT-BR inclui um [roteiro local de build e empacotamento portátil para Windows x64](docs/build-windows-ptbr.md) com versões e SHA-256 fixados, sem instalação global. Os workflows upstream são preservados; consulte o roteiro para evitar publicações duplicadas ao criar a tag manualmente.

O executável de produção no Windows é `target/release/Filide-Fluctus-Cursor.exe`. Para abrir apenas a interface de configuração ou verificar os recursos declarados:

```sh
cargo run --locked -p filide-fluctus-cursor -- --gui
cargo run --locked -p filide-fluctus-cursor -- --capabilities
```

Use uma configuração independente durante testes: `--gui --config <caminho>`. Leia a [documentação de desenvolvimento original](CONTRIBUTING.md), a [arquitetura multiplataforma](docs/platform-architecture.md), a [arquitetura do Linux](docs/linux-architecture.md) e o [workflow de release](.github/workflows/release.yml) para mais detalhes.

## Configuração e logs

| Plataforma | Pasta de configuração | Pasta de logs |
|---|---|---|
| Windows | `%LOCALAPPDATA%\FilideFluctusCursor` | A mesma pasta |
| macOS | `~/Library/Application Support/FilideFluctusCursor` | `~/Library/Logs/FilideFluctusCursor` |
| Linux | `~/.config/FilideFluctusCursor` | `~/.local/state/FilideFluctusCursor` |

No Linux, as variáveis absolutas `XDG_CONFIG_HOME` e `XDG_STATE_HOME` são respeitadas. O log é `app.log`. O arquivo de configuração é criado com base em [default-config.json](assets/default-config.json), quando ausente. Pacotes locais ficam na pasta `packs/` próxima à configuração. O Windows guarda o backup do cursor original em `cursor-scheme-backup.json` e os identificadores de cursor personalizados em `custom-fingerprints.json`.

## Créditos, alterações e licença

- **Projeto original:** [FloranceYeh/Filide-Fluctus-Cursor](https://github.com/FloranceYeh/Filide-Fluctus-Cursor), versão-base 2.7.3.
- **Edição PT-BR:** AdrianoHG, iniciada em 02/01/2027. A localização inclui a interface, mensagens, menus nativos, metadados dos pacotes integrados e documentação de uso. A edição passa a usar o próprio repositório para atualizações e relatórios de problemas.
- **Código-fonte:** [GPL-3.0-only](LICENSE); o código correspondente aos binários distribuídos está neste repositório, na tag de cada versão.
- **Cursores vetoriais integrados:** [Filide Cursor](https://github.com/FloranceYeh/Filide-Cursor), GPLv3, com autoria original preservada.
- **Dependências da edição Windows:** [avisos de terceiros](THIRD-PARTY-NOTICES-WINDOWS.txt), incluindo as fontes padrão usadas pela biblioteca gráfica e os avisos de runtime.
- **Fontes:** [Filide Font](https://github.com/FloranceYeh/Filide-Font), copyright FloranceYeh, sob [SIL Open Font License 1.1](assets/fonts/LICENSE-OFL.txt). Os arquivos de fontes originais não foram modificados.
- Consulte o [histórico em português](CHANGELOG.pt-BR.md) para as alterações desta edição e o [histórico original](CHANGELOG.md) para as demais alterações.

Relate problemas específicos da tradução e desta edição no [repositório do fork](https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues). O projeto original e seus materiais continuam atribuídos aos respectivos autores.
