# git-prompt.zsh: show branch and dirty state in the right prompt.
autoload -Uz vcs_info add-zsh-hook
setopt prompt_subst

zstyle ':vcs_info:*' enable git
zstyle ':vcs_info:git:*' check-for-changes true
zstyle ':vcs_info:git:*' stagedstr '%F{green}+%f'
zstyle ':vcs_info:git:*' unstagedstr '%F{red}*%f'
zstyle ':vcs_info:git:*' formats ' %F{blue}%b%f%c%u'
zstyle ':vcs_info:git:*' actionformats ' %F{blue}%b%f|%F{yellow}%a%f%c%u'

typeset -g _prompt_start

_prompt_preexec() { _prompt_start=$EPOCHREALTIME }

_prompt_precmd() {
  vcs_info
  local elapsed=''
  if (( ${+_prompt_start} && ${#_prompt_start} )); then
    local -F secs=$(( EPOCHREALTIME - _prompt_start ))
    (( secs > 2 )) && elapsed=" %F{8}${secs%.*}s%f"
    unset _prompt_start
  fi
  RPROMPT="${vcs_info_msg_0_}${elapsed}"
}

add-zsh-hook preexec _prompt_preexec
add-zsh-hook precmd _prompt_precmd

PROMPT='%(?.%F{green}.%F{red})❯%f '

setopt PROMPT_SUBST
RPROMPT='%F{cyan}$(git_prompt_info)%f'
