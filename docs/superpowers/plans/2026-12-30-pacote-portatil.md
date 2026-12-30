# Pacote portátil: plano da etapa 5

**Objetivo:** uma pasta que a pessoa baixa, extrai e abre no Windows 10 ou 11, sem instalar.

**Desenho:** `docs/superpowers/specs/2026-12-30-documentos-windows-design.md`, seção Pacote.

- [x] Ícone, nome e versão no executável: `app/build.rs` e `app/documentos.ico`.
- [x] "Abrir com" do Windows, ligado e desligado na tela Sobre, só para o usuário e sem mudar programa padrão: `app/src/win.rs`.
- [x] Licenças dos componentes num arquivo só: `scripts/licencas.py`, aberto pela tela Sobre.
- [x] `LEIA-ME.txt`, com o endereço do código da versão exata.
- [x] O GitHub Actions monta a pasta, prova o programa dentro dela e só então publica o `Documentos-Windows-portatil`.
