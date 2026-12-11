#!/usr/bin/env bash
# Gathers information on oscilloscopes (and other SCPI instruments) on the LAN into one
# text file, for writing a driver. It only asks questions, except with --signal, which
# changes settings and puts them back.
# See README.md next to this file.
#
#   ./scope-info.sh [options] [address…]
set -u

script_version=4
ownoscope=""
outfile=""
sweep=0
waveform=0
signal=0
all=0
hosts=()

usage() {
    cat <<'END'
Usage: ./scope-info.sh [options] [address…]

  address            the instrument's IP address or name (as its network menu shows
                     it), asked as well as what the search finds
  --ownoscope PATH   where ownoscope 0.6.2 is (default: looked for)
  --out FILE         the report (default: scope-info-<date>-<time>.txt)
  --sweep            also try ports 111 and 5025 of every address of this computer's
                     /24 networks (ask whoever runs the network first)
  --waveform         also fetch CH1's samples (may take a while)
  --signal           second round: with the probe compensation signal on CH1, set
                     known values, fetch the samples and put the settings back
  --all              ask every maker's questions, whatever the instrument says it is
END
}

while [ $# -gt 0 ]; do
    case $1 in
        --ownoscope) ownoscope=${2:?--ownoscope needs a path}; shift ;;
        --out) outfile=${2:?--out needs a file}; shift ;;
        --sweep) sweep=1 ;;
        --waveform) waveform=1 ;;
        --signal) signal=1 ;;
        --all) all=1 ;;
        -h | --help) usage; exit 0 ;;
        -*) echo "unknown option $1" >&2; usage >&2; exit 2 ;;
        *) hosts+=("$1") ;;
    esac
    shift
done

if [ -z "$ownoscope" ]; then
    here=$(dirname "$0")
    for candidate in ./ownoscope "$here/ownoscope" "$(command -v ownoscope 2>/dev/null)" \
        "$HOME/.local/bin/ownoscope" "$here/../../target/release/ownoscope"; do
        if [ -n "$candidate" ] && [ -f "$candidate" ] && [ -x "$candidate" ]; then
            ownoscope=$candidate
            break
        fi
    done
fi
[ -n "$outfile" ] || outfile="scope-info-$(date +%Y%m%d-%H%M%S).txt"
: > "$outfile" || exit 1

out() { printf '%s\n' "$*" >> "$outfile"; }
section() { out ""; out "== $* =="; echo "… $*"; }
sub() { out ""; out "[$*]"; }
# Text of an instrument or program, indented and without control characters.
indented() { tr -d '\r' | tr -c '\11\12\40-\176' '.' | sed 's/^/    /' >> "$outfile"; }

# run_ownoscope <arguments…>
run_ownoscope() {
    out "\$ ownoscope $*"
    timeout 60 "$ownoscope" "$@" 2>&1 | indented
    local status=${PIPESTATUS[0]}
    [ "$status" -eq 0 ] || out "    (exit status $status)"
}

port_open() { timeout 2 bash -c 'exec 3<>"/dev/tcp/$1/$2"' _ "$1" "$2" 2>/dev/null; }

# The raw socket of the instrument at hand; makers use different ports.
rawport=5025
rawports="5025 5555 4000 3000"

# One question on the raw socket, one line of answer.
ask() { # host command
    timeout 6 bash -c '
        exec 3<>"/dev/tcp/$1/$3" || exit 1
        printf "%s\n" "$2" >&3
        IFS= read -r -t 4 line <&3
        printf "%s" "$line"
    ' _ "$1" "$2" "$rawport" 2>/dev/null | tr -d '\r' | tr -c '\40-\176' '.'
}

# One question on the raw socket whose answer is a binary block: its size and, in
# hexadecimal, its first bytes.
ask_block() { # host command seconds bytes-shown
    local file size
    file=$(mktemp) || return
    timeout "$3" bash -c '
        exec 3<>"/dev/tcp/$1/$4" || exit 1
        printf "%s\n" "$2" >&3
        cat <&3 > "$3" &
        reader=$!
        size=-1
        # Until nothing more has come for two seconds.
        while sleep 2; do
            now=$(wc -c < "$3")
            [ "$now" -eq "$size" ] && break
            size=$now
        done
        kill "$reader" 2>/dev/null
    ' _ "$1" "$2" "$file" "$rawport" 2>/dev/null
    size=$(wc -c < "$file")
    out "$2 -> $size bytes"
    if [ "$size" -gt 0 ]; then
        out "    start as text: $(head -c 64 "$file" | tr -c '\40-\176' '.')"
        head -c "$4" "$file" | od -An -v -tx1 | sed 's/^/   /' >> "$outfile"
    fi
    rm -f "$file"
}

# Queries of each maker's command set (a model knows part of them): the text ones, the
# binary ones, and those that fetch samples (--waveform).
families=(siglent rigol keysight tektronix rohde lecroy)
questions_for() { # family
    case $1 in
        siglent)
            questions=("CHDR?" "SAST?" "TDIV?" "TRDL?" "SARA?" "MSIZ?" "TRMD?" "TRSE?" "ACQW?" "BWL?"
                "WFSU?" "C1:TRA?" "C2:TRA?" "C3:TRA?" "C4:TRA?" "C1:VDIV?"
                "C1:OFST?" "C1:CPL?" "C1:ATTN?" "C1:INVS?" "C1:UNIT?"
                "C1:SKEW?" "C2:VDIV?" "C2:OFST?" "C2:CPL?" "C1:TRLV?"
                "C1:TRCP?" "C1:TRSL?" "SANU? C1" ":TIMebase:SCALe?"
                ":TIMebase:DELay?" ":ACQuire:SRATe?" ":ACQuire:MDEPth?"
                ":ACQuire:POINts?" ":ACQuire:TYPE?" ":TRIGger:STATus?"
                ":TRIGger:MODE?" ":TRIGger:TYPE?" ":TRIGger:EDGE:SOURce?"
                ":TRIGger:EDGE:LEVel?" ":TRIGger:EDGE:SLOPe?"
                ":CHANnel1:SWITch?" ":CHANnel1:SCALe?" ":CHANnel1:OFFSet?"
                ":CHANnel1:COUPling?" ":CHANnel1:PROBe?" ":CHANnel1:BWLimit?"
                ":CHANnel2:SWITch?" ":CHANnel2:SCALe?" ":WAVeform:SOURce?"
                ":WAVeform:STARt?" ":WAVeform:POINt?" ":WAVeform:MAXPoint?"
                ":WAVeform:INTerval?" ":WAVeform:WIDTh?") ;;
        rigol)
            questions=(":CHANnel1:DISPlay?" ":CHANnel1:SCALe?" ":CHANnel1:OFFSet?"
                ":CHANnel1:COUPling?" ":CHANnel1:PROBe?" ":CHANnel1:BWLimit?"
                ":CHANnel2:DISPlay?" ":CHANnel3:DISPlay?" ":CHANnel4:DISPlay?"
                ":TIMebase:MAIN:SCALe?" ":TIMebase:MAIN:OFFSet?"
                ":ACQuire:SRATe?" ":ACQuire:MDEPth?" ":ACQuire:TYPE?"
                ":TRIGger:STATus?" ":TRIGger:SWEep?" ":TRIGger:MODE?"
                ":TRIGger:EDGe:SOURce?" ":TRIGger:EDGe:LEVel?"
                ":TRIGger:EDGe:SLOPe?" ":WAVeform:SOURce?" ":WAVeform:MODE?"
                ":WAVeform:FORMat?" ":WAVeform:POINts?" ":WAVeform:PREamble?"
                ":WAVeform:STARt?" ":WAVeform:STOP?" ":CHANnel1:UNITs?"
                ":CHANnel1:VERNier?" ":TIMebase:MODE?" ":TIMebase:DELay:ENABle?"
                ":TRIGger:COUPling?" ":TRIGger:HOLDoff?" ":TRIGger:NREJect?"
                ":FUNCtion:WRECord:ENABle?") ;;
        keysight)
            questions=(":CHANnel1:DISPlay?" ":CHANnel1:SCALe?" ":CHANnel1:OFFSet?"
                ":CHANnel1:COUPling?" ":CHANnel1:PROBe?" ":CHANnel2:DISPlay?"
                ":CHANnel3:DISPlay?" ":CHANnel4:DISPlay?" ":TIMebase:SCALe?"
                ":TIMebase:POSition?" ":ACQuire:SRATe?" ":ACQuire:POINts?"
                ":ACQuire:TYPE?" ":TRIGger:MODE?" ":TRIGger:SWEep?"
                ":TRIGger:EDGE:SOURce?" ":TRIGger:EDGE:LEVel?"
                ":TRIGger:EDGE:SLOPe?" ":OPERegister:CONDition?"
                ":WAVeform:SOURce?" ":WAVeform:FORMat?" ":WAVeform:POINts?"
                ":WAVeform:PREamble?") ;;
        tektronix)
            questions=("HEADer?" "SELect:CH1?" "CH1:SCAle?" "CH1:OFFSet?" "CH1:POSition?"
                "CH1:COUPling?" "CH1:PRObe:GAIN?" "SELect:CH2?"
                "HORizontal:SCAle?" "HORizontal:POSition?"
                "HORizontal:RECOrdlength?" "HORizontal:SAMPLERate?"
                "ACQuire:STATE?" "ACQuire:MODe?" "ACQuire:STOPAfter?"
                "TRIGger:STATE?" "TRIGger:A:MODe?" "TRIGger:A:EDGE:SOUrce?"
                "TRIGger:A:LEVel?" "DATa:SOUrce?" "DATa:ENCdg?" "WFMOutpre?"
                "WFMPre?") ;;
        rohde)
            questions=("CHANnel1:STATe?" "CHANnel1:SCALe?" "CHANnel1:OFFSet?" "CHANnel1:POSition?"
                "CHANnel1:COUPling?" "CHANnel2:STATe?" "TIMebase:SCALe?"
                "ACQuire:POINts?" "ACQuire:SRATe?" "ACQuire:STATe?"
                "TRIGger:A:MODE?" "TRIGger:A:SOURce?" "TRIGger:A:LEVel1?"
                "FORMat:DATA?" "CHANnel1:DATA:HEADer?"
                "TIMebase:POSition?" "TIMebase:REFerence?" "TIMebase:ZOOM:STATe?"
                "TIMebase:ROLL:ENABle?" "PROBe1:SETup:TYPE?"
                "PROBe1:SETup:ATTenuation?" "PROBe1:SETup:ATTenuation:MANual?"
                "CHANnel1:POLarity?" "CHANnel1:TYPE?" "CHANnel1:ARIThmetics?"
                "ACQuire:PEAKdetect?" "ACQuire:HRESolution?"
                "ACQuire:SEGMented:STATe?" "CHANnel1:DATA:POINts?"
                "CHANnel1:DATA:YINCrement?" "CHANnel1:DATA:YORigin?"
                "SYSTem:ERRor?") ;;
        lecroy)
            questions=("CHDR?" "SAST?" "TDIV?" "TRDL?" "SARA?" "MSIZ?" "TRMD?" "TRSE?" "ACQW?" "BWL?"
                "WFSU?" "C1:TRA?" "C2:TRA?" "C3:TRA?" "C4:TRA?" "C1:VDIV?"
                "C1:OFST?" "C1:CPL?" "C1:ATTN?" "C1:INVS?" "C1:UNIT?"
                "C1:SKEW?" "C2:VDIV?" "C2:OFST?" "C2:CPL?" "C1:TRLV?"
                "C1:TRCP?" "C1:TRSL?" "SANU? C1") ;;
        *)
            questions=(":CHANnel1:SCALe?" "CH1:SCAle?" ":CH1:SCALe?" "C1:VDIV?" ":TIMebase:SCALe?"
                ":TIMebase:MAIN:SCALe?" "HORizontal:SCAle?"
                ":HORizontal:SCALe?" "TDIV?" ":ACQuire:SRATe?"
                ":TRIGger:STATus?" ":WAVeform:PREamble?") ;;
    esac
}
blocks_for() { # family
    case $1 in
        siglent) blocks=("C1:WF? DESC" ":WAVeform:PREamble?"); samples=("C1:WF? DAT2" ":WAVeform:DATA?") ;;
        rigol) blocks=(); samples=(":WAVeform:DATA?") ;;
        keysight) blocks=(); samples=(":WAVeform:DATA?") ;;
        tektronix) blocks=(); samples=("CURVe?") ;;
        rohde) blocks=(); samples=("CHANnel1:DATA?") ;;
        lecroy) blocks=("C1:WF? DESC"); samples=("C1:WF? DAT1") ;;
        *) blocks=(); samples=() ;;
    esac
}

family_of() { # *IDN? answer
    case $(printf '%s' "${1%%,*}" | tr 'A-Z' 'a-z') in
        *siglent*) echo siglent ;;
        *rigol*) echo rigol ;;
        *keysight*|*agilent*) echo keysight ;;
        *tektronix*) echo tektronix ;;
        *rohde*|*hameg*) echo rohde ;;
        *lecroy*) echo lecroy ;;
        *) echo unknown ;;
    esac
}

# --- The second round (--signal) ---------------------------------------------------
# The only part that sets anything. A setting is changed only after its value was
# read, and every changed one is put back at the end, also after Ctrl-C.

# A command that is not a question; waited for with *OPC? on the same connection.
send() { # host command
    timeout 8 bash -c '
        exec 3<>"/dev/tcp/$1/$3" || exit 1
        printf "%s\n*OPC?\n" "$2" >&3
        IFS= read -r -t 6 line <&3
    ' _ "$1" "$2" "$rawport" 2>/dev/null
    sleep 0.3
}

said() { # command: ask and write down
    local answer
    answer=$(ask "$target" "$1")
    out "$1 -> ${answer:-(no answer)}"
}

errors() {
    local answer n
    # A DS1104Z did not answer this after a trigger level off the screen, and a question
    # without an answer can leave its LAN port dead until it is switched off.
    [ "$round" = rigol ] && return
    for n in 1 2 3 4 5 6 7 8; do
        answer=$(ask "$target" "SYSTem:ERRor?")
        case $answer in '' | 0* | +0*) break ;; esac
        out "    error: $answer"
    done
}

do_it() { # command
    out "> $1"
    send "$target" "$1"
    errors
}

saved_headers=()
saved=()
run_again=""
round=""

change() { # header value
    local header=$1 original known i
    known=0
    for i in ${saved_headers[@]+"${saved_headers[@]}"}; do
        [ "$i" = "$header" ] && known=1
    done
    if [ "$known" -eq 0 ]; then
        original=$(ask "$target" "$header?")
        out "was: $header? -> ${original:-(no answer)}"
        if [ -z "$original" ]; then
            out "    not changed: its value could not be read"
            return
        fi
        # Some answers are the whole command, others only the value.
        case $original in
            "$header "*) ;;
            *) original="$header $original" ;;
        esac
        saved_headers+=("$header")
        saved+=("$original")
    fi
    do_it "$header $2"
}

restore() {
    local command
    [ ${#saved[@]} -gt 0 ] || [ -n "$run_again" ] || return 0
    echo "… putting the settings back"
    out ""
    out "[settings put back]"
    for command in ${saved[@]+"${saved[@]}"}; do
        case $command in
            C1:TRLV\ *) siglent_level "${command#* }" ;;
            *) do_it "$command" ;;
        esac
    done
    [ -n "$run_again" ] && do_it "$run_again"
    saved_headers=()
    saved=()
    run_again=""
}

# Every n-th sample, so that about 1400 cover the whole record.
every() { # the answer that tells the number of samples
    printf '%s' "$1" | awk '{
        v = $NF; n = v + 0
        if (v ~ /[kK]/) n *= 1000
        if (v ~ /M/) n *= 1000000
        s = int(n / 1400); print (s < 1 ? 1 : s)
    }'
}

# The trigger level. Some firmware multiplies what it is sent by the probe factor, and
# answers with the product: then it is sent divided by it.
siglent_level() { # volts at the probe's tip
    local got attn vdiv
    change C1:TRLV "$1"
    said "C1:TRLV?"
    got=$(ask "$target" "C1:TRLV?")
    attn=$(ask "$target" "C1:ATTN?")
    vdiv=$(ask "$target" "C1:VDIV?")
    # Off by more than a tenth of a division: not what was sent.
    got=$(awk -v want="${1%V}" -v got="${got##* }" -v attn="${attn##* }" -v vdiv="${vdiv##* }" 'BEGIN {
        d = got - want; if (d < 0) d = -d
        if (attn + 0 > 0 && d > 0.1 * vdiv) printf "%.4E", want / attn
    }')
    if [ -n "$got" ]; then
        do_it "C1:TRLV ${got}V"
        said "C1:TRLV?"
    fi
}

# What the scope says it is doing. SAST? can stay unanswered once it has stopped.
siglent_state() {
    local mode
    mode=$(ask "$target" "TRMD?")
    out "TRMD? -> ${mode:-(no answer)}"
    said "INR?"
    case $mode in *STOP*) ;; *) said "SAST?" ;; esac
}

siglent_step() { # command seconds
    do_it "$1"
    siglent_state
    sleep "$2"
    siglent_state
}

# How it arms, forces and stops: first with the level above the signal, then in it.
siglent_states() { # new-commands(0/1)
    out ""
    out "states: no trigger comes"
    change C1:OFST -1V
    change TRDL 0S
    change C1:TRSL POS
    siglent_level 4.8V
    siglent_step STOP 0
    siglent_step "TRMD SINGLE" 1
    siglent_step FRTR 1
    siglent_step STOP 0
    siglent_step ARM 1
    siglent_step FRTR 1
    siglent_step ARM 1
    siglent_step "TRMD AUTO" 1
    siglent_step STOP 0
    if [ "$1" -eq 1 ]; then
        for command in ":TRIGger:MODE SINGle" ":TRIGger:MODE FTRIG" ":TRIGger:MODE AUTO" ":TRIGger:STOP"; do
            do_it "$command"
            said ":TRIGger:STATus?"
            sleep 1
            said ":TRIGger:STATus?"
        done
    fi
    out ""
    out "states: the signal triggers"
    siglent_level 1.5V
    siglent_step STOP 0
    siglent_step "TRMD SINGLE" 1
    out ""
    out "channels: both off, then a setting of one that is off"
    change C2:TRA OFF
    change C1:TRA OFF
    said "C1:TRA?"
    said "C2:TRA?"
    change C1:TRA ON
    change C2:TRA OFF
    said "C2:TRA?"
    change C2:CPL D1M
    said "C2:TRA?"
}

siglent_capture() { # new-commands(0/1)
    local q s
    for q in "SAST?" "C1:ATTN?" "C1:VDIV?" "C1:OFST?" "TDIV?" "TRDL?" "C1:TRLV?" "C1:TRSL?" "SARA?" "SANU? C1"; do
        said "$q"
    done
    s=$(every "$(ask "$target" "SANU? C1")")
    ask_block "$target" "C1:WF? DESC" 20 400
    change WFSU "SP,$s,NP,1400,FP,0"
    said "WFSU?"
    ask_block "$target" "C1:WF? DAT2" 90 12000
    if [ "$1" -eq 1 ]; then
        said ":TIMebase:DELay?"
        said ":TRIGger:EDGE:LEVel?"
        said ":ACQuire:MDEPth?"
        change :WAVeform:SOURce C1
        change :WAVeform:STARt 0
        change :WAVeform:INTerval "$s"
        change :WAVeform:POINt 1400
        ask_block "$target" ":WAVeform:PREamble?" 20 400
        ask_block "$target" ":WAVeform:DATA?" 90 12000
    fi
}

siglent_round() {
    local new=0
    [ -n "$(ask "$target" ":ACQuire:SRATe?")" ] && new=1
    change C1:TRA ON
    change C1:ATTN 10
    change C1:VDIV 1.3V
    said "C1:VDIV?"
    change C1:VDIV 1V
    change C1:OFST -1V
    change C1:CPL D1M
    change TDIV 300US
    said "TDIV?"
    change TDIV 500US
    change TRDL 0S
    change TRSE EDGE,SR,C1,HT,OFF
    siglent_level 1.5V
    change C1:TRSL POS
    change TRMD AUTO
    sleep 2
    out ""
    out "capture A: running, offset -1 V, delay 0"
    siglent_capture "$new"
    out ""
    out "capture B: single, offset 0 V, delay 1 ms, falling edge"
    change C1:OFST 0V
    change TRDL 1MS
    change C1:TRSL NEG
    # A second command to arm would stop it.
    do_it STOP
    change TRMD SINGLE
    sleep 2
    siglent_capture "$new"
    siglent_states "$new"
    run_again="TRMD AUTO"
}

rigol_capture() {
    local q
    for q in ":TRIGger:STATus?" ":CHANnel1:SCALe?" ":CHANnel1:OFFSet?" ":TIMebase:MAIN:SCALe?" \
        ":TIMebase:MAIN:OFFSet?" ":TRIGger:EDGe:LEVel?" ":ACQuire:SRATe?" ":ACQuire:MDEPth?"; do
        said "$q"
    done
    ask_block "$target" ":WAVeform:PREamble?" 20 400
    ask_block "$target" ":WAVeform:DATA?" 90 12000
}

rigol_round() {
    case $(ask "$target" ":TRIGger:STATus?") in
        STOP) run_again=":STOP" ;;
        ?*) run_again=":RUN" ;;
    esac
    change :CHANnel1:DISPlay 1
    change :CHANnel1:PROBe 10
    change :CHANnel1:SCALe 1.3
    said ":CHANnel1:SCALe?"
    change :CHANnel1:SCALe 1
    change :CHANnel1:OFFSet -1
    change :CHANnel1:COUPling DC
    change :TIMebase:MAIN:SCALe 0.0003
    said ":TIMebase:MAIN:SCALe?"
    change :TIMebase:MAIN:SCALe 0.0005
    change :TIMebase:MAIN:OFFSet 0
    change :TRIGger:MODE EDGE
    change :TRIGger:EDGe:SOURce CHANnel1
    change :TRIGger:EDGe:LEVel 1.5
    change :TRIGger:EDGe:SLOPe POSitive
    change :TRIGger:SWEep AUTO
    change :WAVeform:SOURce CHANnel1
    change :WAVeform:MODE NORMal
    change :WAVeform:FORMat BYTE
    do_it :RUN
    sleep 2
    out ""
    out "capture A: running, offset -1 V, delay 0"
    rigol_capture
    out ""
    out "capture B: single, offset 0 V, delay 1 ms, falling edge"
    change :CHANnel1:OFFSet 0
    change :TIMebase:MAIN:OFFSet 0.001
    change :TRIGger:EDGe:SLOPe NEGative
    do_it :SINGle
    sleep 2
    rigol_capture
    rigol_states
}

# The state at once, and a few times as it goes on.
states() { # question command
    local n
    do_it "$2"
    for n in 1 2 3 4; do
        said "$1"
        sleep 0.3
    done
}

# How it arms and forces: first with the level above the signal, then in it.
rigol_states() {
    out ""
    out "states: no trigger comes (offset 0 V, level 4.5 V, the signal 0 to 3 V)"
    change :CHANnel1:OFFSet 0
    change :TIMebase:MAIN:OFFSet 0
    change :TRIGger:EDGe:SLOPe POSitive
    change :TRIGger:EDGe:LEVel 4.5
    said ":TRIGger:EDGe:LEVel?"
    states ":TRIGger:STATus?" :SINGle
    states ":TRIGger:STATus?" :TFORce
    states ":TRIGger:STATus?" :SINGle
    states ":TRIGger:STATus?" :STOP
    out ""
    out "states: the signal triggers"
    change :TRIGger:EDGe:LEVel 1.5
    states ":TRIGger:STATus?" :SINGle
    out ""
    out "a trigger on a hidden channel, and one hidden afterwards"
    change :CHANnel2:DISPlay 0
    change :TRIGger:EDGe:SOURce CHANnel2
    said ":TRIGger:EDGe:SOURce?"
    change :CHANnel2:DISPlay 1
    change :TRIGger:EDGe:SOURce CHANnel2
    change :CHANnel2:DISPlay 0
    said ":TRIGger:EDGe:SOURce?"
    change :TRIGger:EDGe:SOURce CHANnel1
    # Shown, so that a trigger that was on it can be put back.
    change :CHANnel2:DISPlay 1
    out ""
    out "capture C: 200 ms/div, forced before the screen was filled"
    change :TIMebase:MAIN:SCALe 0.2
    change :TRIGger:EDGe:LEVel 4.5
    states ":TRIGger:STATus?" :SINGle
    states ":TRIGger:STATus?" :TFORce
    states ":TRIGger:STATus?" :STOP
    said ":WAVeform:STARt?"
    said ":WAVeform:POINts?"
    rigol_capture
    change :TIMebase:MAIN:SCALe 0.0005
    change :TRIGger:EDGe:LEVel 1.5
}

rohde_capture() {
    local q
    for q in "ACQuire:STATe?" "CHANnel1:SCALe?" "CHANnel1:OFFSet?" "CHANnel1:POSition?" "TIMebase:SCALe?" \
        "TIMebase:POSition?" "TRIGger:A:LEVel1?" "ACQuire:SRATe?" "CHANnel1:DATA:HEADer?" \
        "CHANnel1:DATA:XORigin?" "CHANnel1:DATA:XINCrement?" "CHANnel1:DATA:YORigin?" \
        "CHANnel1:DATA:YINCrement?" "CHANnel1:DATA:YRESolution?"; do
        said "$q"
    done
    ask_block "$target" "CHANnel1:DATA?" 90 12000
}

# What STOP, COMPlete and BREak stand for, and which way the offset counts.
rohde_states() {
    out ""
    out "states: no trigger comes (level 4.5 V, the signal 0 to 3 V)"
    change TRIGger:A:EDGE:SLOPe POSitive
    change TRIGger:A:MODE NORMal
    change TRIGger:A:LEVel1 4.5
    said "TRIGger:A:LEVel1?"
    states "ACQuire:STATe?" SINGle
    states "ACQuire:STATe?" "*TRG"
    states "ACQuire:STATe?" SINGle
    states "ACQuire:STATe?" "ACQuire:STATe BREak"
    states "ACQuire:STATe?" SINGle
    states "ACQuire:STATe?" "ACQuire:STATe STOP"
    states "ACQuire:STATe?" STOP
    out ""
    out "states: the signal triggers"
    change TRIGger:A:LEVel1 1.5
    states "ACQuire:STATe?" SINGle
    out ""
    out "capture C: position 0, offset 1 V, delay 0, rising edge"
    change CHANnel1:OFFSet 1
    change TIMebase:POSition 0
    do_it SINGle
    sleep 2
    rohde_capture
    out ""
    out "a trigger on a channel that is off"
    change CHANnel2:STATe 0
    change TRIGger:A:SOURce CH2
    said "TRIGger:A:SOURce?"
    said "CHANnel2:STATe?"
    change TRIGger:A:SOURce CH1
}

rohde_round() {
    case $(ask "$target" "ACQuire:STATe?") in
        STOP* | COMP* | BRE*) run_again="STOP" ;;
        ?*) run_again="RUN" ;;
    esac
    change CHANnel1:STATe 1
    change CHANnel1:SCALe 1.3
    said "CHANnel1:SCALe?"
    change CHANnel1:SCALe 1
    change CHANnel1:OFFSet 0
    change CHANnel1:POSition -1
    change CHANnel1:COUPling DCLimit
    change TIMebase:SCALe 3E-4
    said "TIMebase:SCALe?"
    change TIMebase:SCALe 5E-4
    change TIMebase:POSition 0
    change TRIGger:A:SOURce CH1
    change TRIGger:A:LEVel1 1.5
    change TRIGger:A:EDGE:SLOPe POSitive
    change TRIGger:A:MODE AUTO
    change FORMat:DATA UINT,8
    do_it RUN
    sleep 2
    out ""
    out "capture A: running, position -1 div, delay 0"
    rohde_capture
    out ""
    out "capture B: single, position 0, delay 1 ms, falling edge"
    change CHANnel1:POSition 0
    change TIMebase:POSition 1E-3
    change TRIGger:A:EDGE:SLOPe NEGative
    do_it SINGle
    sleep 2
    rohde_capture
    rohde_states
}

second_round() { # host family
    target=$1
    sub "second round"
    case $2 in
        siglent | rigol | rohde) ;;
        *) out "not written for this make yet"; return ;;
    esac
    echo
    echo "Second round on $1: it changes settings and puts them back at the end."
    echo "Connect CH1's probe, switched to 10X, to the probe compensation output."
    [ "$2" = rohde ] && echo "Set CH1's probe factor on the scope to 10X too (this script cannot)."
    echo "Press Enter when ready, or Ctrl-C to stop."
    read -r _
    trap 'restore; exit 130' INT TERM
    round=$2
    "$2_round"
    restore
    round=""
    trap - INT TERM
}

out "OWNO Scope: instruments on the LAN, report format 1"
out "script: scope-info.sh $script_version"
out "date: $(date -u '+%Y-%m-%d %H:%M:%S UTC')"
out "system: $(uname -srm)"
if [ -r /etc/os-release ]; then
    out "distribution: $(. /etc/os-release; echo "${PRETTY_NAME:-unknown}")"
fi
if [ -n "$ownoscope" ]; then
    out "ownoscope: $("$ownoscope" --version 2>&1) ($ownoscope)"
else
    out "ownoscope: not found (only the standard tools were used)"
    echo "ownoscope was not found: give it with --ownoscope PATH" >&2
fi

section "network of this computer"
if command -v ip >/dev/null; then
    ip -4 -o addr show scope global 2>/dev/null | awk '{print $2, $4}' | indented
fi

search=""
if [ -n "$ownoscope" ]; then
    section "search: ownoscope"
    search=$(timeout 60 "$ownoscope" --list-devices --network 2>&1)
    out "\$ ownoscope --list-devices --network"
    printf '%s\n' "$search" | indented
fi
if command -v avahi-browse >/dev/null; then
    section "search: mDNS (avahi-browse)"
    for service in _lxi._tcp _scpi-raw._tcp _scpi-telnet._tcp _hislip._tcp _vxi-11._tcp; do
        sub "$service"
        seen=$(timeout 8 avahi-browse -rptk "$service" 2>/dev/null | grep '^=')
        if [ -n "$seen" ]; then
            printf '%s\n' "$seen" | indented
            while read -r host; do
                [ -n "$host" ] && hosts+=("$host")
            done < <(printf '%s\n' "$seen" | awk -F';' '$3 == "IPv4" {print $8}')
        fi
    done
fi

# Addresses: what was given, then what was found.
while read -r host; do
    [ -n "$host" ] && hosts+=("$host")
done < <(printf '%s\n' "$search" | sed -nE 's/^scpi:(tcp|vxi11|hislip):(\[[^]]+\]|[^: ]+).*/\2/p' | tr -d '[]')

if [ "$sweep" -eq 1 ]; then
    section "search: sweep of the /24 networks (ports 111, $rawports)"
    own=$(ip -4 -o addr show scope global 2>/dev/null | awk '{split($4, a, "/"); print a[1]}')
    for address in $own; do
        base=${address%.*}
        out "$base.1 to $base.254"
        while read -r host; do
            case " $own " in *" $host "*) continue ;; esac
            hosts+=("$host")
            out "    answers: $host"
        done < <(
            for n in $(seq 1 254); do
                (for p in 111 $rawports; do if port_open "$base.$n" "$p"; then echo "$base.$n"; break; fi; done) &
            done
            wait
        )
    done
fi

if [ ${#hosts[@]} -gt 0 ]; then
    mapfile -t hosts < <(printf '%s\n' "${hosts[@]}" | awk '!seen[$0]++')
fi
out ""
out "instruments: ${#hosts[@]}"

for host in ${hosts[@]+"${hosts[@]}"}; do
    section "instrument $host"
    if command -v ip >/dev/null; then
        mac=$(ip neigh show "$host" 2>/dev/null | sed -nE 's/.*lladdr ([0-9a-f:]+).*/\1/p' | head -n 1)
        out "mac address: ${mac:-unknown}"
    fi

    sub "ports"
    open_raw=()
    for port in 80 111 4880 5024 $rawports; do
        if port_open "$host" "$port"; then
            out "$port: open"
            case " $rawports " in *" $port "*) open_raw+=("$port") ;; esac
        else
            out "$port: closed or filtered"
        fi
    done

    sub "identification"
    idn=""
    rawport=""
    for port in ${open_raw[@]+"${open_raw[@]}"}; do
        rawport=$port
        answer=$(ask "$host" "*IDN?")
        out "raw socket, port $port: *IDN? -> ${answer:-(no answer)}"
        if [[ $answer == *,* ]]; then
            idn=$answer
            break
        fi
        rawport=""
    done
    if [ -n "$ownoscope" ]; then
        # Every way the search found, and the usual ones.
        connections=$({
            printf '%s\n' "$search" | awk -v h="$host" '
                $1 ~ /^scpi:(tcp|vxi11|hislip):/ { split($1, p, ":"); if (p[3] == h) print $1 }'
            printf 'scpi:tcp:%s:%s\nscpi:vxi11:%s:inst0\nscpi:hislip:%s\n' "$host" "${rawport:-5025}" "$host" "$host"
        } | sed 's/^\(scpi:hislip:[^:]*\)$/\1:4880:hislip0/' | awk '!seen[$0]++')
        for connection in $connections; do
            run_ownoscope --scpi-query "$connection" "*IDN?"
            if [ -z "$idn" ]; then
                idn=$(timeout 30 "$ownoscope" --scpi-query "$connection" "*IDN?" 2>/dev/null |
                    sed -n 's/^\*IDN? → //p' | head -n 1)
            fi
        done
    fi

    sub "LXI identification page"
    if command -v curl >/dev/null; then
        page=$(curl -s -m 5 "http://$host/lxi/identification" | head -c 20000)
        if [ -n "$page" ]; then printf '%s\n' "$page" | indented; else out "(none)"; fi
    else
        out "(no curl)"
    fi

    family=$(family_of "$idn")
    if [ "$all" -eq 1 ]; then
        asked=()
        for f in "${families[@]}"; do
            questions_for "$f"
            asked+=("${questions[@]}")
        done
        mapfile -t questions < <(printf '%s\n' "${asked[@]}" | awk '!seen[$0]++')
    else
        questions_for "$family"
    fi
    questions=("*IDN?" "*OPT?" "${questions[@]}" "SYSTem:ERRor?")
    blocks_for "$family"
    [ "$waveform" -eq 1 ] && blocks+=(${samples[@]+"${samples[@]}"})

    sub "questions"
    out "command set: $family"
    if [ -n "$rawport" ]; then
        out "over the raw socket, port $rawport"
        for question in "${questions[@]}"; do
            answer=$(ask "$host" "$question")
            out "$question -> ${answer:-(no answer)}"
        done
        sub "blocks"
        for question in ${blocks[@]+"${blocks[@]}"}; do
            case $question in
                *DESC | *PREamble?) ask_block "$host" "$question" 20 400 ;;
                *) ask_block "$host" "$question" 90 4096 ;;
            esac
        done
        [ "$signal" -eq 1 ] && [ -n "$idn" ] && second_round "$host" "$family"
    elif [ -n "$ownoscope" ] && [ -n "$idn" ]; then
        out "no raw socket answered: over VXI-11 with ownoscope"
        for question in "${questions[@]}"; do
            run_ownoscope --scpi-query "scpi:vxi11:$host:inst0" "$question"
        done
    else
        out "nothing answered *IDN?: nothing more asked"
    fi
done

out ""
out "== end =="
echo
echo "Report written to $outfile (${#hosts[@]} instrument(s))."
if [ ${#hosts[@]} -eq 0 ]; then
    echo "Nothing found. Run it again with the scope's IP address: ./scope-info.sh 192.168.1.50"
fi
