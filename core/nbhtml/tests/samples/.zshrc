# ~/.zshrc
export EDITOR=nvim
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"

HISTFILE=~/.zsh_history
HISTSIZE=50000
SAVEHIST=50000
setopt share_history hist_ignore_dups hist_reduce_blanks auto_cd

autoload -Uz compinit && compinit
zstyle ':completion:*' matcher-list 'm:{a-z}={A-Z}'

alias ll='ls -lah'
alias gs='git status -sb'
alias gl='git log --oneline --graph -20'

mkcd() { mkdir -p -- "$1" && cd -- "$1" }

if command -v fzf >/dev/null; then
  source <(fzf --zsh)
fi

[[ -f ~/.zshrc.local ]] && source ~/.zshrc.local
source ~/.config/zsh/git-prompt.zsh

typeset -A opts
for f in *(N.); do
  print -r -- "${(U)f:t}"
done
