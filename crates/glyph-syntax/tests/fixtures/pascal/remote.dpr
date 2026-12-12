program Remote;

{$APPTYPE CONSOLE}

uses
  System.SysUtils;

type
  TNumbers<T> = class
  strict private
    FItems: TArray<T>;
  public
    [Volatile]
    Count: Integer;
    function First: T;
  end;

  TCallback = reference to procedure(const AText: string);

function TNumbers<T>.First: T;
begin
  Result := FItems[0];
end;

var
  Print: TCallback;
  Numbers: TNumbers<Integer>;

begin
  Print := procedure(const AText: string)
    begin
      WriteLn(AText);
    end;
  Numbers := TNumbers<Integer>.Create;
  try
    Print(IntToStr(Numbers.Count));
  finally
    Numbers.Free;
  end;
end.
