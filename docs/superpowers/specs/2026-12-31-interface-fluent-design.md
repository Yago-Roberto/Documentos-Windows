# Interface em Fluent Design

**Situação:** concept aprovado em 31/12/2026. Falta aprovar este documento.

**Concept:** https://claude.ai/artifact/Wtj6hys3tL4WcA8eJ1Ki6Y (nove telas, mais a folha do ícone; o Mica
aparece simulado). Ele manda na
aparência; este documento manda no comportamento.

## Por quê

A versão 0.1.1 deixou o programa igual ao Documentos para Android, com o visual da One UI. No Windows ele parece um app de
celular. A interface passa a seguir o Fluent Design, para parecer um programa do Windows 11.

## Objetivos

- Todas as telas no Fluent, nos temas claro e escuro, sem perder nenhuma função nem atalho.
- Fundo Mica e cor de destaque do Windows, como no FCE.
- Tema claro, escuro ou o do Windows, à escolha de quem usa.
- Ícones oficiais do Fluent e um ícone de programa que combine com os do Office.

## Fora do escopo

- Mudar o `nucleo`, os formatos ou as regras de gravação.
- Mudar o app Android.
- O Acrylic dos menus, animações e o modo de alto contraste do Windows.
- Publicar uma versão nova.

## O que não pode acontecer

- Um controle aparecer sem funcionar.
- A janela perder arrastar, maximizar, encaixar nas bordas ou redimensionar.
- Texto com contraste menor que 4,5:1, inclusive em cima da cor de destaque.
- O ícone se passar por um produto da Microsoft.

## Caminhos

1. **Redesenhar em cima do FLTK (escolhido).** O programa já desenha os próprios controles, então mudam os desenhos e as medidas.
   O autoteste, os atalhos e o pacote continuam. O FCE já faz o Mica assim. Em troca, os menus ficam sem o Acrylic.
2. **Trocar para WinUI 3.** Os controles seriam os do Windows, mas a janela inteira teria de ser reescrita, e o pacote portátil
   passaria a levar o Windows App SDK.
3. **Trocar só cores e cantos.** É o menor trabalho, mas os títulos grandes, as pílulas e a barra flutuante continuariam com
   cara de Android.

## Decidido com o autor

- O Mica, a cor de destaque e a escolha do tema funcionam como no FCE.
- O cartaz com a prévia sai do Conversor.
- Os ícones vêm da coleção oficial da Microsoft.
- O ícone do programa combina com o pacote Office: é a opção A do concept, três folhas em camadas com a placa da letra D.

## Aparência

### Cores

`Tema` (`app/src/tela.rs`) troca os valores e ganha os campos que faltam. Onde o Mica aparece, a cor da
primeira linha é a que vale sem ele.

| Uso | Claro | Escuro |
|---|---|---|
| Fundo da janela, menu e barra de título | `F3F3F3` | `202020` |
| Área de conteúdo | `F9F9F9` | `272727` |
| Cartão | `FFFFFF` | `323232` |
| Borda de cartão e divisória | `E5E5E5` | `3D3D3D` |
| Texto | `1B1B1B` | `FFFFFF` |
| Texto secundário | `5C5C5C` | `C8C8C8` |
| Mouse em cima e item escolhido | `EAEAEA` | `2E2E2E` |
| Botão e campo | `FEFEFE` | `373737` |
| Borda de botão e campo | `DADADA`, embaixo `BDBDBD` | `454545` |
| Em volta das páginas | `EBEBEB` | `1C1C1C` |
| Menu suspenso | `FCFCFC` | `2C2C2C` |
| Destaque, sem o do Windows | `005FB8`, texto branco | `60CDFF`, texto preto |

A cor de erro atual continua.

### Tema, Mica e cor de destaque

O código vem de `fce-app/src/tema.rs`, do repositório `Yago-Roberto/fce-estrutural` (commit `27d0039`, MIT, do mesmo autor), com os
testes dele.

- **Tema:** claro, escuro ou o do Windows, que é o padrão. A escolha vale na hora para a janela, a barra de título e os campos. O
  modo noturno das páginas continua separado.
- **Mica:** `DWMWA_SYSTEMBACKDROP_TYPE` com `DwmExtendFrameIntoClientArea`. Depois de desenhar, a janela passa pela função que dá
  transparência ao fundo, porque o GDI não grava transparência. Ele aparece na barra de título e no menu lateral. A área de
  conteúdo é opaca, para a leitura não mudar com o papel de parede.
- Sem o Mica, no Windows 10 ou nas primeiras versões do 11, a opção aparece desligada, com o texto "Só no Windows 11.", e o fundo é liso.
- Sem escolha de quem usa, o Mica começa desligado em computador com até 6 GB de memória ou 2 núcleos, como no FCE.
- **Cor de destaque:** `AccentPalette`, em `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent`. O tema claro usa a
  quinta cor e o escuro usa a segunda. Uma cor sem contraste se aproxima do preto ou do branco até chegar a 4,5:1.
- Com a opção desligada, o destaque é a framboesa do ícone: `D6246A` no claro e `FF9DBE` no escuro. Sem `AccentPalette` no
  Windows, a opção não aparece e vale o destaque da tabela.
- `conferir_monitor` acompanha a mudança do tema e do destaque com o programa aberto.
- As três escolhas ficam em `preferencias.txt`. Um valor estragado ou ausente vira o padrão.

### Letras e medidas

- Segoe UI: título de página em 28 Semibold, título de diálogo em 20 Semibold, grupo em 14 Semibold, corpo em 14, legenda em 12.
- Cantos: 4 em botões, campos, itens e cartões; 8 em menus suspensos, diálogos, abas e no canto da área de conteúdo.
- Alturas: botão e campo 32, botão da barra de comandos 36, linha dos recentes 40, linha de arquivo nas ferramentas 48.
- Foco do teclado: contorno de 2 na cor do texto, com o canto do controle.

### Ícones da interface

- Coleção `microsoft/fluentui-system-icons`, licença MIT, versão 1.1.348. O site Fluenticons é um visualizador dela, de outro autor.
- Só os SVGs usados entram no repositório, em `app/icones/`, e vão dentro do executável. Nada é baixado ao compilar.
- `icones.rs` troca os desenhos à mão por esses arquivos. Usa o de 16 em lugares pequenos e o de 20 no resto; o preenchido
  marca o item escolhido.
- A coleção não tem um ícone de tarja. O nosso continua, redesenhado na mesma grade e espessura.
- `scripts/licencas.py` acrescenta a licença MIT da coleção ao `LICENCAS.txt`.

## Telas

- **Barra de título:** ícone do programa, abas, botão de abrir e os botões da janela, em 40 de altura. A aba ativa se junta à área
  de conteúdo. Um ponto marca o documento com mudanças. Abas demais encolhem, como hoje.
- **Menu lateral:** 220 de largura com nomes, ou 48 só com ícones. As regras de quando ele encolhe continuam. O item atual tem o
  marcador de destaque à esquerda.
- **Recentes:** tabela com Nome, Pasta, Aberto e Tamanho, em grupos por dia. Os filtros por tipo são sublinhados. O ícone do tipo
  substitui a etiqueta colorida.
- **Documento:** barra de comandos fixa com miniaturas, ferramentas, desfazer, refazer, pesquisar, imprimir, mais opções e Salvar.
  Com pouca largura, as ferramentas ficam só com o ícone.
- **Opções da ferramenta:** uma segunda linha, com cores, espessura ou tamanho e o botão de concluir. Ela só existe com uma
  ferramenta ligada ou uma assinatura a fixar. Ao aparecer ou sumir, a página que está sendo lida não pula.
- **Barra de status:** número da página, página inteira e zoom. O controle deslizante vai de 25% a 400%, com 100% no meio;
  fora dessa faixa ele encosta na ponta e o número mostra o valor real.
- **Pesquisa no documento:** painel suspenso no alto à direita, com as mesmas funções.
- **Ferramentas:** cartões em três colunas, que viram duas ou uma quando falta largura.
- **Conversor e ferramentas de arquivo:** lista à esquerda, opções em cartões à direita e botão principal no pé. Os formatos ficam
  numa grade de três colunas. O código da prévia sai junto com o cartaz.
- **Configurações:** toma o lugar do Sobre no menu. Linhas com título, explicação e controle, em três grupos: Aparência (tema, Mica e cor
  de destaque), Arquivos (Abrir com e lista de recentes) e Sobre (versão, código-fonte e licenças).
- **Diálogos:** botões da mesma largura no rodapé, com o principal à esquerda. "Descartar" passa a "Não salvar". Enter e Esc fazem o
  mesmo de hoje.
- **Senha, erro, assinatura, sumário e Organizar páginas** não estão no concept e seguem as mesmas cores, medidas e controles.

## Abas na barra de título

É a parte com mais risco. O programa assume a moldura da janela no `win.rs`:

- `WM_NCCALCSIZE` tira a barra de título do Windows e mantém as bordas de redimensionar. Maximizada, a janela desconta a borda
  que sobra para fora da tela.
- `WM_NCHITTEST` devolve `HTCAPTION` no espaço vazio, as bordas nos cantos e `HTMAXBUTTON` no botão de maximizar, para o Windows 11
  mostrar os modelos de encaixe.
- Arrastar, dois cliques, Win+setas, Alt+Espaço e o clique direito na barra continuam a cargo do Windows.

Esta parte é feita primeiro, sozinha, e testada no Windows. Se alguma dessas ações falhar e não tiver conserto simples, a
barra do Windows volta e as abas ficam logo abaixo dela, com o resto igual. Fora do Windows, só para desenvolvimento, vale essa
segunda forma.

No FCE o Mica convive com a barra de título do Windows. Aqui ele é testado junto com a moldura própria, já nesta parte.

## Ordem

1. Barra de título com abas, já com o Mica.
2. Tema, destaque, cores, letras, medidas e ícones.
3. Menu lateral, Recentes e Configurações.
4. Documento: barra de comandos, opções, barra de status, pesquisa e painéis.
5. Ferramentas, Conversor, menus e diálogos.
6. Ícone do programa: `documentos.ico`, com 16, 20, 24, 32, 40, 48, 64, 128 e 256, e `documentos.png`.

## Como saber que está certo

- Os testes do `nucleo` continuam passando.
- O autoteste passa no Windows, pelo GitHub Actions, e as fotos de cada tela são comparadas com o concept nos dois temas.
- Testes trazidos do FCE: contraste do destaque com azul, amarelo e preto, e a transparência que conserva o desenho.
- Testes novos: as três preferências vão e voltam, e um valor estragado vira o padrão.
- O autoteste troca o tema e o destaque nas Configurações e confere as cores da janela.
- Um script fotografa a tela no Windows, como no FCE, porque a captura do próprio programa não mostra o Mica.
- O autoteste confere que ligar uma ferramenta não muda a página que está sendo lida.
- As fotos cobrem 100% e 150% de escala, e a janela no menor tamanho, de 720 por 480.
- O autor confere à mão, no próprio PC: arrastar, encaixar, maximizar, dois monitores com escalas diferentes e a troca da cor de
  destaque com o programa aberto.

## Escolhas de quem escreveu, para conferir

- Segoe UI também no Windows 11, em vez da Segoe UI Variable, para o texto ter a mesma medida nos dois sistemas.
- O Mica fica só na barra de título e no menu lateral.
- Com o destaque do Windows desligado, vale a framboesa, no papel que o verde tem no FCE.
- Miniaturas e Imprimir ganham botão na barra de comandos e continuam no menu Mais.
- O controle de zoom vai de 25% a 400%.
- O ícone fica em framboesa, a cor em que a opção A foi apresentada, longe do azul do Word e do verde do Excel.
- A ordem das partes, com a de maior risco primeiro.
