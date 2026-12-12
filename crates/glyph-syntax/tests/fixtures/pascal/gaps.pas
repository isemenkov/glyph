unit Gaps;

interface

const
  Bits = %1010;
  Octal = &17;

type
  TSides = 3..12;

implementation

procedure Branches;
begin
{$IFDEF FPC}
  if True then begin
{$ELSE}
  if False then begin
{$ENDIF}
    WriteLn('x');
  end;
end;

end.
