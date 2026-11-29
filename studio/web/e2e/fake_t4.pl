#!/usr/bin/perl
# A fake LabJack T4 for the Hardware mode e2e specs: Modbus TCP on 127.0.0.1 (inside the studio's container, never anywhere
# else). AIN0 (float32 at register 0) reads 1.5 V; DAC0 (float32 at 1000) takes writes. Functions 3, 4, 6 and 16 only.
# Usage: fake_t4.pl PORT STATEFILE. After every write it rewrites STATEFILE with `dac0=<volts> writes=<n>`, so a spec can read
# what the studio did with `docker exec ff-e2e cat STATEFILE`.
use strict;
use warnings;
use IO::Select;
use IO::Socket::INET;

my ($port, $state) = @ARGV;
my %reg = (0 => 0x3FC0, 1 => 0);    # 1.5 as float32, high word first
my $writes = 0;
my $srv = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => $port, Listen => 8, ReuseAddr => 1) or die "listen: $!";
my $sel = IO::Select->new($srv);
my %buf;

sub save {
    my $dac = unpack('f>', pack('n2', $reg{1000} // 0, $reg{1001} // 0));
    open(my $f, '>', "$state.tmp") or die;
    print $f "dac0=$dac writes=$writes\n";
    close $f;
    rename "$state.tmp", $state;
}

sub answer {
    my ($c, $tid, $unit, $pdu) = @_;
    my ($fc, $a, $q) = unpack('Cnn', $pdu);
    my $body;
    if ($fc == 3 || $fc == 4) {
        $body = pack('CC', $fc, 2 * $q) . pack('n*', map { $reg{$a + $_} // 0 } 0 .. $q - 1);
    } elsif ($fc == 6) {
        $reg{$a} = $q;
        $writes++;
        $body = $pdu;
        save();
    } elsif ($fc == 16) {
        my @w = unpack('n*', substr($pdu, 6));
        $reg{$a + $_} = $w[$_] for 0 .. $q - 1;
        $writes++;
        $body = pack('Cnn', $fc, $a, $q);
        save();
    } else {
        $body = pack('CC', $fc | 0x80, 1);
    }
    print $c pack('nnnC', $tid, 0, length($body) + 1, $unit) . $body;
}

open(my $p, '>', "$state.pid") or die;
print $p "$$\n";
close $p;
save();
while (1) {
    for my $c ($sel->can_read(0.5)) {
        if ($c == $srv) { $sel->add($srv->accept); next; }
        my $n = sysread($c, my $chunk, 512);
        if (!$n) { $sel->remove($c); delete $buf{$c}; close $c; next; }
        $buf{$c} .= $chunk;
        while (length($buf{$c}) >= 7) {
            my ($tid, $proto, $len, $unit) = unpack('nnnC', $buf{$c});
            last if length($buf{$c}) < 6 + $len;
            answer($c, $tid, $unit, substr($buf{$c}, 7, $len - 1));
            $buf{$c} = substr($buf{$c}, 6 + $len);
        }
    }
}
