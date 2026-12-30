# Ferramentas e conversor: plano da etapa 4

**Objetivo:** as telas de Ferramentas e Conversor do concept aprovado, ligadas ao que o `nucleo` já faz.

**Desenho:** `docs/superpowers/specs/2026-12-30-documentos-windows-design.md`.

**Arquitetura:** o Conversor e cada ferramenta são uma *bancada*: uma lista de arquivos à esquerda, as opções à direita e um
botão que faz o trabalho. Dividir e Organizar mostram as páginas no lugar da lista. O trabalho roda numa thread, um de cada vez,
com andamento e Cancelar. Assinar, Preencher formulário e Tarjar abrem o arquivo no editor, já com a ferramenta certa.

## Regras
- O resultado é sempre um arquivo novo, ao lado do original ou na pasta escolhida, e nunca toma o lugar de outro.
- Um arquivo com problema não para os outros: o motivo aparece na linha dele.
- Renomear mostra o nome novo antes, nunca passa por cima de um arquivo e pode ser desfeito.
- Um arquivo aberto com mudanças por salvar não entra: o programa pede para salvar antes.

## Tarefas
### 1. `nucleo/src/renomear.rs`
`ocupados(pasta, arquivos)`, `aplicar(arquivos, propostas, ocupados, andar) -> Renomeados`, `desfazer(&Renomeados)`.
- [x] Teste: troca em roda, subpasta, nome que surgiu depois da prévia, arquivo que sumiu, desfazer.

### 2. `app/src/bancada.rs`
O estado de cada bancada, o que impede de começar e a thread do trabalho.
- [x] Teste: cada ferramenta com arquivos de verdade, erro num arquivo do lote e cancelamento.

### 3. `app/src/oficina.rs` e `janela.rs`
- [x] Ferramentas, com soltar arquivo em cima; Conversor; cada bancada; tema escuro e janela estreita.

### 4. Prova
- [x] O autoteste usa cada ferramenta pela janela e confere os arquivos gerados.
- [x] GitHub Actions verde no Linux e no Windows.
